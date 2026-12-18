// SPDX-License-Identifier: GPL-2.0-or-later
// Rust translation of Computer/FlyingComputer.cpp (without airspeed,
// AGL, engine noise and release detection, which the WASM wrapper never
// provides) and Computer/StateClock.hpp.

use crate::circling::DeltaTime;

/// StateClock<MAX_VALUE, MAX_DELTA>
#[derive(Clone, Copy, Default)]
struct StateClock<const MAX_VALUE: u32, const MAX_DELTA: u32> {
    value: f64,
}

impl<const MAX_VALUE: u32, const MAX_DELTA: u32> StateClock<MAX_VALUE, MAX_DELTA> {
    fn clear(&mut self) {
        self.value = 0.0;
    }
    fn is_defined(&self) -> bool {
        self.value > 0.0
    }
    fn limit(delta: f64) -> f64 {
        delta.min(MAX_DELTA as f64)
    }
    fn add(&mut self, delta: f64) {
        self.value += Self::limit(delta);
        if self.value > MAX_VALUE as f64 {
            self.value = MAX_VALUE as f64;
        }
    }
    fn subtract(&mut self, delta: f64) {
        self.value -= Self::limit(delta);
        if self.value < 0.0 {
            self.value = 0.0;
        }
    }
    fn at_least(&self, other: f64) -> bool {
        self.value >= other
    }
}

#[derive(Clone, Copy, Default)]
pub struct FlyingState {
    pub flying: bool,
    pub on_ground: bool,
}

#[derive(Clone, Default)]
pub struct FlyingComputer {
    delta_time: DeltaTime,
    stationary_clock: StateClock<60, 5>,
    moving_clock: StateClock<30, 5>,
    climbing_clock: StateClock<20, 5>,
    climbing_altitude: f64,
    last_ground_altitude: f64,
}

impl FlyingComputer {
    pub fn new() -> Self {
        let mut c = Self::default();
        c.reset();
        c
    }

    pub fn reset(&mut self) {
        self.delta_time.reset();
        self.stationary_clock.clear();
        self.moving_clock.clear();
        self.climbing_clock.clear();
        self.climbing_altitude = 0.0;
        self.last_ground_altitude = -1.0;
    }

    fn check(&mut self, state: &mut FlyingState) {
        if !state.flying {
            // moving for 10 s: certainly flying
            if self.moving_clock.at_least(10.0) {
                state.flying = true;
            }
        } else if !self.moving_clock.is_defined() {
            // not moving anymore: probably not flying
            state.flying = false;
        }

        // wait for 10 s without movement to be sure we are on the ground
        state.on_ground = !state.flying && self.stationary_clock.at_least(10.0);
    }

    fn moving(&mut self, state: &mut FlyingState, dt: f64) {
        self.moving_clock.add(dt);
        // moving: certainly not on the ground
        self.stationary_clock.clear();
        self.check(state);
    }

    fn stationary(&mut self, state: &mut FlyingState, dt: f64) {
        if self.moving_clock.is_defined() {
            self.moving_clock.subtract(dt);
        }
        self.stationary_clock.add(dt);
        self.check(state);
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

    /// Without an airspeed probe the speed is the ground speed.
    pub fn compute(
        &mut self,
        mut takeoff_speed: f64,
        time: f64,
        altitude: f64,
        ground_speed: f64,
        state: &mut FlyingState,
    ) {
        let dt = self.delta_time.update(time, 0.5, 20.0);
        if dt < 0.0 {
            self.reset();
            *state = FlyingState::default();
        }
        if dt <= 0.0 {
            return;
        }

        if self.last_ground_altitude >= 0.0 && altitude > self.last_ground_altitude + 250.0 {
            // lower the "not moving" threshold high above the airfield
            let dh = altitude - self.last_ground_altitude;
            if dh > 1000.0 {
                takeoff_speed /= 4.0;
            } else if dh > 500.0 {
                takeoff_speed /= 2.0;
            } else {
                takeoff_speed = takeoff_speed * 2.0 / 3.0;
            }
        }

        if ground_speed >= takeoff_speed {
            self.moving(state, dt);
        } else if !state.flying
            // CheckLandingSpeed(): below half the take-off speed
            || (!(ground_speed >= takeoff_speed / 2.0) && !self.check_climbing(dt, altitude))
        {
            self.stationary(state, dt);
        }

        if state.on_ground {
            self.last_ground_altitude = altitude;
        }
    }
}
