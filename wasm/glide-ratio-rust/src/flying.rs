// SPDX-License-Identifier: GPL-2.0-or-later
//! Rust translation of `XCSoar` (<https://github.com/XCSoar/XCSoar>):
//! `src/Computer/FlyingComputer.cpp` (without airspeed, AGL, engine noise
//! and release detection, which the WASM wrapper never provides) and
//! `src/Computer/StateClock.hpp`.

use crate::circling::{DeltaTime, TimeStep};

/// Bounded accumulator corresponding to C++ `StateClock<MAX_VALUE, MAX_DELTA>`.
#[derive(Clone, Copy, Debug, Default)]
struct StateClock<const MAX_VALUE: u32, const MAX_DELTA: u32> {
    value: f64,
}

impl<const MAX_VALUE: u32, const MAX_DELTA: u32> StateClock<MAX_VALUE, MAX_DELTA> {
    fn clear(&mut self) {
        self.value = 0.0;
    }

    fn is_defined(self) -> bool {
        self.value > 0.0
    }

    fn limit(delta: f64) -> f64 {
        delta.min(f64::from(MAX_DELTA))
    }

    fn add(&mut self, delta: f64) {
        self.value = (self.value + Self::limit(delta)).clamp(0.0, f64::from(MAX_VALUE));
    }

    fn subtract(&mut self, delta: f64) {
        self.value = (self.value - Self::limit(delta)).clamp(0.0, f64::from(MAX_VALUE));
    }

    fn at_least(self, other: f64) -> bool {
        self.value >= other
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FlyingState {
    pub flying: bool,
    pub on_ground: bool,
}

#[derive(Clone, Debug, Default)]
pub struct FlyingComputer {
    delta_time: DeltaTime,
    stationary_clock: StateClock<60, 5>,
    moving_clock: StateClock<30, 5>,
    climbing_clock: StateClock<20, 5>,
    climbing_altitude: f64,
    last_ground_altitude: Option<f64>,
    state: FlyingState,
}

impl FlyingComputer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    #[must_use]
    pub const fn state(&self) -> FlyingState {
        self.state
    }

    pub fn set_flying(&mut self, flying: bool) {
        self.state.flying = flying;
    }

    fn check(&mut self) {
        if !self.state.flying {
            // Moving for 10 s: certainly flying.
            if self.moving_clock.at_least(10.0) {
                self.state.flying = true;
            }
        } else if !self.moving_clock.is_defined() {
            // Not moving anymore: probably not flying.
            self.state.flying = false;
        }

        // Wait for 10 s without movement to be sure we are on the ground.
        self.state.on_ground = !self.state.flying && self.stationary_clock.at_least(10.0);
    }

    fn moving(&mut self, dt: f64) {
        self.moving_clock.add(dt);
        // Moving: certainly not on the ground.
        self.stationary_clock.clear();
        self.check();
    }

    fn stationary(&mut self, dt: f64) {
        if self.moving_clock.is_defined() {
            self.moving_clock.subtract(dt);
        }
        self.stationary_clock.add(dt);
        self.check();
    }

    fn check_climbing(&mut self, dt: f64, altitude: f64) -> bool {
        if altitude > self.climbing_altitude + 0.1 {
            self.climbing_clock.add(dt);
        } else {
            self.climbing_clock.subtract(dt);
        }
        self.climbing_altitude = altitude;
        self.climbing_clock.at_least(dt + 1.0)
    }

    /// Updates flight state from time, altitude and ground speed (without an
    /// airspeed probe, speed is the ground speed) and returns the new state.
    pub fn compute(
        &mut self,
        mut takeoff_speed: f64,
        time: f64,
        altitude: f64,
        ground_speed: f64,
    ) -> FlyingState {
        let dt = match self.delta_time.update(time, 0.5, 20.0) {
            TimeStep::Delta(dt) => dt,
            TimeStep::Warp => {
                self.reset();
                return self.state;
            }
            TimeStep::TooSmall => return self.state,
        };

        if let Some(ground_alt) = self.last_ground_altitude {
            if altitude > ground_alt + 250.0 {
                // Lower the "not moving" threshold high above the airfield.
                let dh = altitude - ground_alt;
                if dh > 1000.0 {
                    takeoff_speed /= 4.0;
                } else if dh > 500.0 {
                    takeoff_speed /= 2.0;
                } else {
                    takeoff_speed = takeoff_speed * 2.0 / 3.0;
                }
            }
        }

        if ground_speed >= takeoff_speed {
            self.moving(dt);
        } else if !self.state.flying
            // CheckLandingSpeed(): below half the take-off speed.
            || (ground_speed < takeoff_speed / 2.0 && !self.check_climbing(dt, altitude))
        {
            self.stationary(dt);
        }

        if self.state.on_ground {
            self.last_ground_altitude = Some(altitude);
        }

        self.state
    }
}
