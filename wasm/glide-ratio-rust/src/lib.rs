// SPDX-License-Identifier: GPL-2.0-or-later
//! Rust translation of XCSoar's glide ratio computation
//! (`GlideRatioComputer`, `GlideRatioCalculator`, `CirclingComputer`,
//! `FlyingComputer`) exposed to JavaScript through wasm-bindgen.

pub mod circling;
pub mod engine;
pub mod flying;
pub mod geo;
pub mod glide;

use engine::{Engine, Output};
use js_sys::{Object, Reflect};
use wasm_bindgen::prelude::*;

fn set(o: &Object, key: &str, value: JsValue) {
    let _ = Reflect::set(o, &JsValue::from_str(key), &value);
}

fn base(out: &Output) -> Object {
    let o = Object::new();
    set(&o, "gr", out.gr.into());
    set(&o, "averageGr", out.average_gr.into());
    o
}

fn with_circling(o: &Object, out: &Output) {
    set(o, "circling", out.circling.into());
    set(o, "turning", out.turning.into());
    set(o, "turnRate", out.turn_rate.into());
}

/// Glide ratio computer (XCSoar `GlideRatioComputer`).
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
    pub fn new() -> GlideRatioComputer {
        GlideRatioComputer {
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
    /// * `seconds` - 15, 30, 60, 90, 120 or 180; any other value selects 60.
    #[wasm_bindgen(js_name = setAverageTime)]
    pub fn set_average_time(&mut self, seconds: u32) {
        self.engine.set_average_time(seconds);
    }

    /// Ground speed above which the aircraft is considered flying.
    ///
    /// * `mps` - speed in metres per second.
    #[wasm_bindgen(js_name = setTakeoffSpeed)]
    pub fn set_takeoff_speed(&mut self, mps: f64) {
        self.engine.set_takeoff_speed(mps);
    }

    /// Selects takeoff speed, averaging window and minimum step length.
    ///
    /// * `profile` - "glider" (10 m/s, 60 s, 3 m; default), "hangglider"
    ///   (5 m/s, 60 s, 2 m) or "paraglider" (3 m/s, 30 s, 1 m).
    #[wasm_bindgen(js_name = setProfile)]
    pub fn set_profile(&mut self, profile: &str) {
        self.engine.set_profile(profile);
    }

    /// Simplest entry point: only a GPS fix is needed. Ground speed and
    /// track are derived from the previous fix; flying and circling are
    /// detected from them.
    ///
    /// * `lat`, `lon` - position in degrees (WGS84).
    /// * `altitude` - altitude in metres.
    /// * `timestamp` - time of the fix in seconds, strictly increasing, > 0.
    ///
    /// Returns `{gr, averageGr, circling, turning, turnRate, flying, onGround}`.
    #[wasm_bindgen(js_name = computeFromFix)]
    pub fn compute_from_fix(&mut self, lat: f64, lon: f64, altitude: f64, timestamp: f64) -> Object {
        let out = self.engine.compute_from_fix(lat, lon, altitude, timestamp);
        let o = base(&out);
        with_circling(&o, &out);
        set(&o, "flying", out.flying.into());
        set(&o, "onGround", out.on_ground.into());
        o
    }
}

impl Default for GlideRatioComputer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
