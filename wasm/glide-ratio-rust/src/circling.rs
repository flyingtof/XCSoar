// SPDX-License-Identifier: GPL-2.0-or-later
//! Rust translation of `XCSoar` (<https://github.com/XCSoar/XCSoar>):
//! `src/Computer/CirclingComputer.cpp` (`TurnRate` and `Turning`) and
//! `src/time/DeltaTime.cpp`.

use crate::geo::as_delta;
use crate::glide::low_pass_filter;

/// Result of advancing a [`DeltaTime`] tracker.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TimeStep {
    /// Positive elapsed time in seconds within bounds.
    Delta(f64),
    /// First sample, or elapsed time below `min_delta` / small backwards jump.
    TooSmall,
    /// Large backwards jump or gap exceeding 4 hours.
    Warp,
}

/// `src/time/DeltaTime.cpp`
#[derive(Clone, Copy, Debug, Default)]
pub struct DeltaTime {
    last_time: Option<f64>,
}

impl DeltaTime {
    pub fn reset(&mut self) {
        self.last_time = None;
    }

    pub fn update(&mut self, current: f64, min_delta: f64, warp_tolerance: f64) -> TimeStep {
        let Some(last) = self.last_time else {
            self.last_time = Some(current);
            return TimeStep::TooSmall;
        };

        if current < last {
            let delta = last - current;
            self.last_time = Some(current);
            return if delta < warp_tolerance {
                TimeStep::TooSmall
            } else {
                TimeStep::Warp
            };
        }

        let delta = current - last;
        if delta < min_delta {
            return TimeStep::TooSmall;
        }

        self.last_time = Some(current);

        if delta > 4.0 * 3600.0 {
            return TimeStep::Warp;
        }
        TimeStep::Delta(delta)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CirclingMode {
    #[default]
    Cruise,
    PossibleClimb,
    Climb,
    PossibleCruise,
}

pub const CRUISE_TO_CIRCLING_THRESHOLD: f64 = 15.0;
pub const CIRCLING_TO_CRUISE_THRESHOLD: f64 = 10.0;
/// `MIN_TURN_RATE` = 4 degrees/s, in radians.
const MIN_TURN_RATE: f64 = 4.0 * std::f64::consts::PI / 180.0;
const MAX_TURN_RATE: f64 = 50.0 * std::f64::consts::PI / 180.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CirclingInfo {
    pub turning: bool,
    pub circling: bool,
    pub turn_mode: CirclingMode,
    /// radians per second
    pub turn_rate_smoothed: f64,
}

#[derive(Clone, Debug, Default)]
pub struct CirclingComputer {
    last_track: f64,
    turn_rate_delta_time: DeltaTime,
    turning_delta_time: DeltaTime,
    turn_start_time: f64,
    info: CirclingInfo,
}

impl CirclingComputer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.last_track = 0.0;
        self.turn_rate_delta_time.reset();
        self.turning_delta_time.reset();
        self.turn_start_time = 0.0;
        self.info = CirclingInfo::default();
    }

    #[must_use]
    pub const fn state(&self) -> CirclingInfo {
        self.info
    }

    pub fn set_circling(&mut self, circling: bool) {
        self.info.circling = circling;
    }

    /// Updates smoothed turn rate and circling detection from `track` (radians)
    /// and `time` (seconds), returning the updated [`CirclingInfo`].
    pub fn update(&mut self, time: f64, track: f64, flying: bool) -> CirclingInfo {
        self.update_turn_rate(time, track, flying);
        self.update_turning(time, flying);
        self.info
    }

    fn update_turn_rate(&mut self, time: f64, track: f64, flying: bool) {
        if !flying {
            self.info.turn_rate_smoothed = 0.0;
            self.last_track = track;
            self.turn_rate_delta_time.update(time, 1.0 / 3.0, 10.0);
            return;
        }

        let was_defined = self.turn_rate_delta_time.last_time.is_some();
        let step = self.turn_rate_delta_time.update(time, 1.0 / 3.0, 10.0);

        if !was_defined {
            self.info.turn_rate_smoothed = 0.0;
            self.last_track = track;
            return;
        }

        match step {
            TimeStep::Warp => {
                self.info.turn_rate_smoothed = 0.0;
                self.last_track = track;
            }
            TimeStep::Delta(dt) => {
                let turn_rate = as_delta(track - self.last_track) / dt;
                // limit rate to 50 deg per second
                let clamped = turn_rate.clamp(-MAX_TURN_RATE, MAX_TURN_RATE);
                self.info.turn_rate_smoothed =
                    low_pass_filter(self.info.turn_rate_smoothed, clamped, 0.3);
                self.last_track = track;
            }
            TimeStep::TooSmall => {}
        }
    }

    fn update_turning(&mut self, time: f64, flying: bool) {
        // You can't be circling unless you're flying.
        if !flying {
            return;
        }

        if !matches!(
            self.turning_delta_time.update(time, 0.0, 0.0),
            TimeStep::Delta(dt) if dt > 0.0
        ) {
            return;
        }

        self.info.turning = self.info.turn_rate_smoothed.abs() >= MIN_TURN_RATE;

        match self.info.turn_mode {
            CirclingMode::Cruise => {
                if self.info.turning {
                    self.turn_start_time = time;
                    self.info.turn_mode = CirclingMode::PossibleClimb;
                }
            }
            CirclingMode::PossibleClimb => {
                if self.info.turning {
                    if time - self.turn_start_time > CRUISE_TO_CIRCLING_THRESHOLD {
                        self.info.circling = true;
                        self.info.turn_mode = CirclingMode::Climb;
                    }
                } else {
                    self.info.turn_mode = CirclingMode::Cruise;
                }
            }
            CirclingMode::Climb => {
                if !self.info.turning {
                    self.turn_start_time = time;
                    self.info.turn_mode = CirclingMode::PossibleCruise;
                }
            }
            CirclingMode::PossibleCruise => {
                if self.info.turning {
                    self.info.turn_mode = CirclingMode::Climb;
                } else if time - self.turn_start_time > CIRCLING_TO_CRUISE_THRESHOLD {
                    self.info.circling = false;
                    self.info.turn_mode = CirclingMode::Cruise;
                }
            }
        }
    }
}
