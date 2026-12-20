// SPDX-License-Identifier: GPL-2.0-or-later
//! Rust translation of `XCSoar`'s (<https://github.com/XCSoar/XCSoar>) glide
//! ratio computation (`GlideRatioComputer`, `GlideRatioCalculator`,
//! `CirclingComputer`, `FlyingComputer`) exposed to JavaScript through
//! `wasm-bindgen`.

pub mod circling;
pub mod engine;
pub mod flying;
pub mod geo;
pub mod glide;

use engine::{AverageWindow, Engine, Output, Profile};
use geo::{Fix, GeoPoint};
use js_sys::{Object, Reflect};
use wasm_bindgen::prelude::*;

fn set(obj: &Object, key: &str, value: &JsValue) {
    let _ = Reflect::set(obj, &JsValue::from_str(key), value);
}

fn output_to_js(out: Output) -> Object {
    let obj = Object::new();
    set(&obj, "gr", &out.gr.into());
    set(&obj, "averageGr", &out.average_gr.into());
    set(&obj, "circling", &out.circling.into());
    set(&obj, "turning", &out.turning.into());
    set(&obj, "turnRate", &out.turn_rate.into());
    set(&obj, "flying", &out.flying.into());
    set(&obj, "onGround", &out.on_ground.into());
    obj
}

/// Glide ratio computer (`XCSoar` `GlideRatioComputer`).
///
/// `computeFromFix` returns an object with `gr` (instantaneous glide
/// ratio, low-pass filtered; 999 when invalid) and `averageGr` (glide ratio
/// averaged over the averaging window; 0 when there is no data yet), plus
/// circling and flying state.
/// Timestamps are in seconds, strictly increasing and > 0.
#[wasm_bindgen(js_name = GlideRatioComputer)]
pub struct GlideRatioComputer {
    engine: Engine,
}

#[wasm_bindgen(js_class = GlideRatioComputer)]
impl GlideRatioComputer {
    /// Creates a computer with the "glider" profile and a 60 s average.
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new() -> Self {
        Self {
            engine: Engine::new(),
        }
    }

    /// Forgets all state (positions, averages, circling and flying detection).
    /// Keeps the settings (average time, takeoff speed, profile).
    pub fn reset(&mut self) {
        self.engine.reset();
    }

    /// Length of the averaging window used for `averageGr`.
    ///
    /// Like `XCSoar`, the window counts accepted fixes, not seconds: it is
    /// that many seconds only with one fix per second. Steps shorter than
    /// the profile's minimum (1 to 3 m) or longer than 150 m are skipped,
    /// so with 10 fixes/s or with sparse fixes (e.g. 35 m/s every 5 s)
    /// `averageGr` may stay unavailable (0).
    ///
    /// The new length applies when the average restarts, i.e. after the
    /// next circling or `reset()`.
    ///
    /// * `seconds` - 15, 30, 60, 90, 120 or 180; any other value selects 60.
    #[wasm_bindgen(js_name = setAverageTime)]
    pub fn set_average_time(&mut self, seconds: u32) {
        self.engine
            .set_average_window(AverageWindow::try_from(seconds).unwrap_or_default());
    }

    /// Ground speed above which the aircraft is considered flying.
    ///
    /// * `mps` - speed in metres per second; values that are not finite and
    ///   positive are ignored.
    #[wasm_bindgen(js_name = setTakeoffSpeed)]
    pub fn set_takeoff_speed(&mut self, mps: f64) {
        self.engine.set_takeoff_speed(mps);
    }

    /// Selects takeoff speed, averaging window and minimum step length.
    ///
    /// * `profile` - "glider" (10 m/s, 60 s, 3 m; default), "hangglider"
    ///   (5 m/s, 60 s, 2 m) or "paraglider" (3 m/s, 30 s, 1 m).
    ///
    /// The takeoff speed and minimum step apply at once, the averaging
    /// window when the average restarts (see `setAverageTime`). Selecting a
    /// profile overrides an earlier `setTakeoffSpeed`.
    #[wasm_bindgen(js_name = setProfile)]
    pub fn set_profile(&mut self, profile: &str) {
        self.engine
            .set_profile(profile.parse::<Profile>().unwrap_or_default());
    }

    /// Simplest entry point: only a GPS fix is needed. Ground speed and
    /// track are derived from the previous fix; flying and circling are
    /// detected from them.
    ///
    /// * `lat`, `lon` - position in degrees (WGS84).
    /// * `altitude` - altitude in metres.
    /// * `timestamp` - time of the fix in seconds, strictly increasing, > 0.
    ///
    /// A fix with a value that is not finite, or outside the globe, is
    /// ignored: the current outputs are returned unchanged.
    ///
    /// Returns `{gr, averageGr, circling, turning, turnRate, flying, onGround}`.
    #[wasm_bindgen(js_name = computeFromFix)]
    pub fn compute_from_fix(
        &mut self,
        lat: f64,
        lon: f64,
        altitude: f64,
        timestamp: f64,
    ) -> Object {
        let fix = Fix {
            location: GeoPoint::new(lat, lon),
            altitude,
            timestamp,
        };
        output_to_js(self.engine.compute_from_fix(fix))
    }
}

impl Default for GlideRatioComputer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod golden_tests;
#[cfg(test)]
mod tests;
