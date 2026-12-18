// SPDX-License-Identifier: GPL-2.0-or-later
// Rust translation of Computer/CirclingComputer.cpp (TurnRate and Turning)
// and the DeltaTime / StateClock helpers.

use crate::geo::as_delta;
use crate::glide::low_pass_filter;

/// time/DeltaTime.cpp
#[derive(Clone, Copy, Default)]
pub struct DeltaTime {
    last_time: Option<f64>,
}

impl DeltaTime {
    pub fn reset(&mut self) {
        self.last_time = None;
    }

    pub fn is_defined(&self) -> bool {
        self.last_time.is_some()
    }

    /// Returns the time difference, 0 if too small, -1 on time warp.
    pub fn update(&mut self, current: f64, min_delta: f64, warp_tolerance: f64) -> f64 {
        let last = match self.last_time {
            None => {
                self.last_time = Some(current);
                return 0.0;
            }
            Some(l) => l,
        };

        if current < last {
            let delta = last - current;
            self.last_time = Some(current);
            return if delta < warp_tolerance { 0.0 } else { -1.0 };
        }

        let delta = current - last;
        if delta < min_delta {
            return 0.0;
        }

        self.last_time = Some(current);

        if delta > 4.0 * 3600.0 {
            return -1.0;
        }
        delta
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CirclingMode {
    Cruise,
    PossibleClimb,
    Climb,
    PossibleCruise,
}

pub const CRUISE_TO_CIRCLING_THRESHOLD: f64 = 15.0;
pub const CIRCLING_TO_CRUISE_THRESHOLD: f64 = 10.0;
/// MIN_TURN_RATE = 4 degrees/s, in radians
const MIN_TURN_RATE: f64 = 4.0 * std::f64::consts::PI / 180.0;
const MAX_TURN_RATE: f64 = 50.0 * std::f64::consts::PI / 180.0;

#[derive(Clone, Copy)]
pub struct CirclingInfo {
    pub turning: bool,
    pub circling: bool,
    pub turn_mode: CirclingMode,
    /// radians per second
    pub turn_rate_smoothed: f64,
}

impl Default for CirclingInfo {
    fn default() -> Self {
        Self {
            turning: false,
            circling: false,
            turn_mode: CirclingMode::Cruise,
            turn_rate_smoothed: 0.0,
        }
    }
}

#[derive(Clone, Default)]
pub struct CirclingComputer {
    last_track: f64,
    turn_rate_delta_time: DeltaTime,
    turning_delta_time: DeltaTime,
    turn_start_time: f64,
}

impl CirclingComputer {
    pub fn reset(&mut self) {
        self.turn_rate_delta_time.reset();
        self.turning_delta_time.reset();
    }

    /// `track` in radians, `time` in seconds (time is always available here)
    pub fn turn_rate(&mut self, info: &mut CirclingInfo, time: f64, track: f64, flying: bool) {
        if !flying || !self.turn_rate_delta_time.is_defined() {
            info.turn_rate_smoothed = 0.0;
            self.last_track = track;
            self.turn_rate_delta_time.update(time, 1.0 / 3.0, 10.0);
            return;
        }

        let dt = self.turn_rate_delta_time.update(time, 1.0 / 3.0, 10.0);
        if dt < 0.0 {
            info.turn_rate_smoothed = 0.0;
            self.last_track = track;
            return;
        }

        if dt > 0.0 {
            let turn_rate = as_delta(track - self.last_track) / dt;
            // limit rate to 50 deg per second
            let clamped = turn_rate.clamp(-MAX_TURN_RATE, MAX_TURN_RATE);
            info.turn_rate_smoothed = low_pass_filter(info.turn_rate_smoothed, clamped, 0.3);
            self.last_track = track;
        }
    }

    pub fn turning(&mut self, info: &mut CirclingInfo, time: f64, flying: bool) {
        // You can't be circling unless you're flying
        if !flying {
            return;
        }

        let dt = self.turning_delta_time.update(time, 0.0, 0.0);
        if dt <= 0.0 {
            return;
        }

        info.turning = info.turn_rate_smoothed.abs() >= MIN_TURN_RATE;

        match info.turn_mode {
            CirclingMode::Cruise => {
                if info.turning {
                    self.turn_start_time = time;
                    info.turn_mode = CirclingMode::PossibleClimb;
                }
            }
            CirclingMode::PossibleClimb => {
                if info.turning {
                    if time - self.turn_start_time > CRUISE_TO_CIRCLING_THRESHOLD {
                        info.circling = true;
                        info.turn_mode = CirclingMode::Climb;
                    }
                } else {
                    info.turn_mode = CirclingMode::Cruise;
                }
            }
            CirclingMode::Climb => {
                if !info.turning {
                    self.turn_start_time = time;
                    info.turn_mode = CirclingMode::PossibleCruise;
                }
            }
            CirclingMode::PossibleCruise => {
                if !info.turning {
                    if time - self.turn_start_time > CIRCLING_TO_CRUISE_THRESHOLD {
                        info.circling = false;
                        info.turn_mode = CirclingMode::Cruise;
                    }
                } else {
                    info.turn_mode = CirclingMode::Climb;
                }
            }
        }
    }
}
