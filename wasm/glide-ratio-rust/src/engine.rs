// SPDX-License-Identifier: GPL-2.0-or-later
//! Pure-Rust engine chaining flying detection, circling detection and glide
//! ratio computation the way `XCSoar` does, from GPS fixes only.

use std::str::FromStr;

use crate::circling::{CirclingComputer, DeltaTime, TimeStep};
use crate::flying::FlyingComputer;
use crate::geo::{Fix, GeoPoint};
pub use crate::glide::AverageWindow;
use crate::glide::GlideRatioComputer;

/// `GlideComputerAirData::FlightTimes()` resets the whole flight when time
/// goes back by this much (seconds), or forward by more than 4 hours.
const TIME_WARP_TOLERANCE: f64 = 180.0;

/// Aircraft profile preset controlling takeoff speed, averaging window and
/// minimum step distance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Profile {
    #[default]
    Glider,
    HangGlider,
    Paraglider,
}

impl Profile {
    #[must_use]
    pub const fn params(self) -> (f64, AverageWindow, u32) {
        match self {
            Self::Paraglider => (3.0, AverageWindow::S30, 1),
            Self::HangGlider => (5.0, AverageWindow::S60, 2),
            Self::Glider => (10.0, AverageWindow::S60, 3),
        }
    }
}

impl FromStr for Profile {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "glider" => Ok(Self::Glider),
            "hangglider" => Ok(Self::HangGlider),
            "paraglider" => Ok(Self::Paraglider),
            _ => Err(()),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct Output {
    pub gr: f64,
    pub average_gr: f64,
    pub circling: bool,
    pub turning: bool,
    /// Degrees per second.
    pub turn_rate: f64,
    pub flying: bool,
    pub on_ground: bool,
}

#[derive(Clone, Copy, Debug)]
struct PrevFix {
    location: GeoPoint,
    timestamp: f64,
}

#[derive(Clone, Debug)]
pub struct Engine {
    glide: GlideRatioComputer,
    circling: CirclingComputer,
    flying: FlyingComputer,
    takeoff_speed: f64,
    average_window: AverageWindow,
    /// Previous fix and derived track, for [`Self::compute_from_fix`].
    prev_fix: Option<PrevFix>,
    derived_track: f64,
    /// Time warp detection of [`Self::compute_from_fix`].
    time_warp: DeltaTime,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    #[must_use]
    pub fn new() -> Self {
        Self {
            glide: GlideRatioComputer::new(),
            circling: CirclingComputer::new(),
            flying: FlyingComputer::new(),
            takeoff_speed: 10.0,
            average_window: AverageWindow::S60,
            prev_fix: None,
            derived_track: 0.0,
            time_warp: DeltaTime::default(),
        }
    }

    pub fn reset(&mut self) {
        self.glide.reset();
        self.circling.reset();
        self.flying.reset();
        self.prev_fix = None;
        self.derived_track = 0.0;
        self.time_warp.reset();
    }

    pub fn set_average_window(&mut self, window: AverageWindow) {
        self.average_window = window;
    }

    /// Ignores values that are not finite and positive.
    pub fn set_takeoff_speed(&mut self, mps: f64) {
        if mps.is_finite() && mps > 0.0 {
            self.takeoff_speed = mps;
        }
    }

    pub fn set_profile(&mut self, profile: Profile) {
        let (speed, window, min_dist) = profile.params();
        self.takeoff_speed = speed;
        self.average_window = window;
        self.glide.set_min_distance(min_dist);
    }

    pub fn compute(&mut self, fix: Fix, flying: bool, circling: bool) -> Output {
        self.flying.set_flying(flying);
        self.circling.set_circling(circling);
        self.glide
            .compute(fix, flying, circling, self.average_window);
        self.output()
    }

    pub fn compute_auto(&mut self, fix: Fix, track_deg: f64, flying: bool) -> Output {
        self.flying.set_flying(flying);
        let info = self
            .circling
            .update(fix.timestamp, track_deg.to_radians(), flying);
        self.glide
            .compute(fix, flying, info.circling, self.average_window);
        self.output()
    }

    pub fn compute_full(&mut self, fix: Fix, track_deg: f64, ground_speed: f64) -> Output {
        let flight = self.flying.compute(
            self.takeoff_speed,
            fix.timestamp,
            fix.altitude,
            ground_speed,
        );
        self.compute_auto(fix, track_deg, flight.flying)
    }

    /// Only position, altitude and time are given: ground speed and track
    /// are derived from the previous fix, then forwarded to [`Self::compute_full`].
    ///
    /// Like `XCSoar` (`GlideComputerAirData::FlightTimes()`), a time warp
    /// (time going back by 3 minutes or more, or a gap above 4 hours)
    /// resets the flight; the settings are kept.
    ///
    /// An invalid fix (see [`Fix::is_valid`]) is ignored: the state is
    /// left untouched and the current outputs are returned.
    pub fn compute_from_fix(&mut self, fix: Fix) -> Output {
        if !fix.is_valid() {
            return self.output();
        }

        if self.time_warp.update(fix.timestamp, 0.0, TIME_WARP_TOLERANCE) == TimeStep::Warp {
            self.reset();
            self.time_warp.update(fix.timestamp, 0.0, TIME_WARP_TOLERANCE);
        }

        let mut speed = 0.0;
        if let Some(prev) = self.prev_fix {
            let dt = fix.timestamp - prev.timestamp;
            if dt > 0.0 {
                let d = prev.location.distance_to(fix.location);
                speed = d / dt;
                // Keep the last track when (almost) not moving.
                if d > 0.0 {
                    self.derived_track = prev.location.bearing_to(fix.location);
                }
            }
        }
        // Follow time when it goes back too: keeping the latest fix would
        // derive no speed until time caught up. A repeated time stamp keeps
        // the previous fix.
        #[allow(clippy::float_cmp)]
        let new_time = self
            .prev_fix
            .is_none_or(|prev| fix.timestamp != prev.timestamp);
        if new_time {
            self.prev_fix = Some(PrevFix {
                location: fix.location,
                timestamp: fix.timestamp,
            });
        }
        self.compute_full(fix, self.derived_track, speed)
    }

    #[must_use]
    fn output(&self) -> Output {
        let glide = self.glide.state();
        let circling = self.circling.state();
        let flight = self.flying.state();
        Output {
            gr: glide.gr,
            average_gr: glide.average_gr.as_f64(),
            circling: circling.circling,
            turning: circling.turning,
            turn_rate: circling.turn_rate_smoothed.to_degrees(),
            flying: flight.flying,
            on_ground: flight.on_ground,
        }
    }
}
