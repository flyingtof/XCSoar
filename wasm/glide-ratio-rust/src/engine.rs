// SPDX-License-Identifier: GPL-2.0-or-later
// Pure-Rust engine mirroring the embind wrapper of the C++ build.

use crate::circling::{CirclingComputer, CirclingInfo};
use crate::flying::{FlyingComputer, FlyingState};
use crate::geo::{bearing_s, distance_s};
use crate::glide::GlideRatioComputer;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Output {
    pub gr: f64,
    pub average_gr: f64,
    pub circling: bool,
    pub turning: bool,
    /// degrees per second
    pub turn_rate: f64,
    pub flying: bool,
    pub on_ground: bool,
}

#[derive(Clone)]
pub struct Engine {
    glide: GlideRatioComputer,
    circling_computer: CirclingComputer,
    flying_computer: FlyingComputer,
    takeoff_speed: f64,
    average_seconds: u16,
    circling: CirclingInfo,
    flight: FlyingState,
    gr: f64,
    average_gr: f64,
    /// previous fix (lat, lon, timestamp) and derived track, for `compute_from_fix`
    prev_fix: Option<(f64, f64, f64)>,
    derived_track: f64,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        Self {
            glide: GlideRatioComputer::new(),
            circling_computer: CirclingComputer::default(),
            flying_computer: FlyingComputer::new(),
            takeoff_speed: 10.0,
            average_seconds: 60,
            circling: CirclingInfo::default(),
            flight: FlyingState::default(),
            gr: 0.0,
            average_gr: 0.0,
            prev_fix: None,
            derived_track: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.glide.reset();
        self.circling_computer.reset();
        self.flying_computer.reset();
        self.circling = CirclingInfo::default();
        self.flight = FlyingState::default();
        self.gr = 0.0;
        self.average_gr = 0.0;
        self.prev_fix = None;
        self.derived_track = 0.0;
    }

    pub fn set_average_time(&mut self, seconds: u32) {
        self.average_seconds = match seconds {
            15 | 30 | 60 | 90 | 120 | 180 => seconds as u16,
            _ => 60,
        };
    }

    pub fn set_takeoff_speed(&mut self, mps: f64) {
        self.takeoff_speed = mps;
    }

    pub fn set_profile(&mut self, profile: &str) {
        let (speed, avg, min_dist) = match profile {
            "paraglider" => (3.0, 30, 1),
            "hangglider" => (5.0, 60, 2),
            _ => (10.0, 60, 3),
        };
        self.takeoff_speed = speed;
        self.set_average_time(avg);
        self.glide.set_min_distance(min_dist);
    }

    pub fn compute(
        &mut self,
        lat: f64,
        lon: f64,
        altitude: f64,
        flying: bool,
        circling: bool,
        timestamp: f64,
    ) -> Output {
        self.flight.flying = flying;
        self.circling.circling = circling;
        self.glide.compute(
            lat,
            lon,
            altitude,
            timestamp,
            flying,
            circling,
            self.average_seconds,
            &mut self.gr,
            &mut self.average_gr,
        );
        self.output()
    }

    pub fn compute_auto(
        &mut self,
        lat: f64,
        lon: f64,
        altitude: f64,
        track_deg: f64,
        flying: bool,
        timestamp: f64,
    ) -> Output {
        self.flight.flying = flying;
        let track = track_deg.to_radians();
        self.circling_computer
            .turn_rate(&mut self.circling, timestamp, track, flying);
        self.circling_computer
            .turning(&mut self.circling, timestamp, flying);
        let circling = self.circling.circling;
        self.compute(lat, lon, altitude, flying, circling, timestamp)
    }

    pub fn compute_full(
        &mut self,
        lat: f64,
        lon: f64,
        altitude: f64,
        track_deg: f64,
        ground_speed: f64,
        timestamp: f64,
    ) -> Output {
        self.flying_computer.compute(
            self.takeoff_speed,
            timestamp,
            altitude,
            ground_speed,
            &mut self.flight,
        );
        let flying = self.flight.flying;
        self.compute_auto(lat, lon, altitude, track_deg, flying, timestamp)
    }

    /// Only position, altitude and time are given: ground speed and track
    /// are derived from the previous fix, then everything as `compute_full`.
    pub fn compute_from_fix(&mut self, lat: f64, lon: f64, altitude: f64, timestamp: f64) -> Output {
        let mut speed = 0.0;
        if let Some((plat, plon, pt)) = self.prev_fix {
            let dt = timestamp - pt;
            if dt > 0.0 {
                let d = distance_s(plat, plon, lat, lon);
                speed = d / dt;
                // keep the last track when (almost) not moving
                if d > 0.0 {
                    self.derived_track = bearing_s(plat, plon, lat, lon);
                }
            }
        }
        if self.prev_fix.map_or(true, |(_, _, pt)| timestamp > pt) {
            self.prev_fix = Some((lat, lon, timestamp));
        }
        let track = self.derived_track;
        self.compute_full(lat, lon, altitude, track, speed, timestamp)
    }

    fn output(&self) -> Output {
        Output {
            gr: self.gr,
            average_gr: self.average_gr,
            circling: self.circling.circling,
            turning: self.circling.turning,
            turn_rate: self.circling.turn_rate_smoothed.to_degrees(),
            flying: self.flight.flying,
            on_ground: self.flight.on_ground,
        }
    }
}
