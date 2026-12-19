// SPDX-License-Identifier: GPL-2.0-or-later
//! Rust translation of `XCSoar` (<https://github.com/XCSoar/XCSoar>):
//! `src/Computer/GlideRatioCalculator.cpp` and
//! `src/Computer/GlideRatioComputer.cpp`.

use crate::geo::{Fix, GeoPoint};

pub const INVALID_GR: f64 = 999.0;
/// Above this efficiency, report [`INVALID_GR`].
const MAX_EFFICIENCY_SHOW: f64 = 200.0;
const MAX_WINDOW_SECONDS: usize = 180;
const MIN_STEP_DISTANCE_MAX: u32 = 150;

/// Supported averaging windows for [`GlideRatioCalculator`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u16)]
pub enum AverageWindow {
    S15 = 15,
    S30 = 30,
    #[default]
    S60 = 60,
    S90 = 90,
    S120 = 120,
    S180 = 180,
}

impl AverageWindow {
    #[must_use]
    pub const fn as_seconds(self) -> usize {
        self as usize
    }
}

impl TryFrom<u32> for AverageWindow {
    type Error = ();

    fn try_from(seconds: u32) -> Result<Self, Self::Error> {
        match seconds {
            15 => Ok(Self::S15),
            30 => Ok(Self::S30),
            60 => Ok(Self::S60),
            90 => Ok(Self::S90),
            120 => Ok(Self::S120),
            180 => Ok(Self::S180),
            _ => Err(()),
        }
    }
}

/// Typed result of [`GlideRatioCalculator::calculate`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AverageGlideRatio {
    /// Not enough samples yet (mapped to `0.0` in the JS API).
    #[default]
    Unavailable,
    /// Zero altitude loss or efficiency above `MAX_EFFICIENCY_SHOW`
    /// (mapped to [`INVALID_GR`] in the JS API).
    Infinite,
    /// Computed average glide ratio.
    Value(f64),
}

impl AverageGlideRatio {
    #[must_use]
    pub const fn as_f64(self) -> f64 {
        match self {
            Self::Unavailable => 0.0,
            Self::Infinite => INVALID_GR,
            Self::Value(v) => v,
        }
    }
}

/// Current glide ratio outputs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GlideRatioOutput {
    pub gr: f64,
    pub average_gr: AverageGlideRatio,
}

/// `src/Math/LowPassFilter.hpp`
#[must_use]
pub fn low_pass_filter(y_last: f64, x_in: f64, fact: f64) -> f64 {
    (1.0 - fact) * y_last + fact * x_in
}

#[derive(Clone, Copy, Debug, Default)]
struct Record {
    distance: u32,
    altitude: i32,
}

/// `GlideRatioCalculator`: ring buffer of `(distance, altitude)` steps.
#[derive(Clone, Debug)]
pub struct GlideRatioCalculator {
    records: [Record; MAX_WINDOW_SECONDS],
    total_distance: u32,
    head: Option<usize>,
    size: usize,
    full: bool,
    min_distance: u32,
}

impl GlideRatioCalculator {
    #[must_use]
    pub fn new() -> Self {
        Self {
            records: [Record::default(); MAX_WINDOW_SECONDS],
            total_distance: 0,
            head: None,
            size: AverageWindow::S60.as_seconds(),
            full: false,
            min_distance: 3,
        }
    }

    pub fn set_min_distance(&mut self, min_distance: u32) {
        self.min_distance = min_distance;
    }

    pub fn initialize(&mut self, window: AverageWindow) {
        self.total_distance = 0;
        self.head = None;
        self.size = window.as_seconds();
        self.full = false;
    }

    pub fn add(&mut self, distance: u32, altitude: i32) {
        if distance < self.min_distance || distance > MIN_STEP_DISTANCE_MAX {
            // Just ignore, no need to reset the ring buffer.
            return;
        }

        let next = match self.head {
            None => 0,
            Some(h) if h + 1 >= self.size => {
                self.full = true;
                0
            }
            Some(h) => h + 1,
        };

        // Need to fill up buffer before starting to empty it.
        if self.full {
            self.total_distance = self
                .total_distance
                .wrapping_sub(self.records[next].distance);
        }
        self.total_distance = self.total_distance.wrapping_add(distance);
        self.records[next] = Record { distance, altitude };
        self.head = Some(next);
    }

    #[must_use]
    pub fn calculate(&self) -> AverageGlideRatio {
        let Some(head) = self.head else {
            return AverageGlideRatio::Unavailable;
        };

        let oldest = if !self.full {
            if head == 0 {
                return AverageGlideRatio::Unavailable;
            }
            0
        } else if head + 1 < self.size {
            head + 1
        } else {
            0
        };

        let alt_diff = self.records[oldest]
            .altitude
            .wrapping_sub(self.records[head].altitude);
        if alt_diff == 0 {
            return AverageGlideRatio::Infinite;
        }

        let eff = f64::from(self.total_distance) / f64::from(alt_diff);
        if eff > MAX_EFFICIENCY_SHOW {
            AverageGlideRatio::Infinite
        } else {
            AverageGlideRatio::Value(eff)
        }
    }
}

impl Default for GlideRatioCalculator {
    fn default() -> Self {
        Self::new()
    }
}

/// Limit glide ratio to reasonable values.
fn limit_gr(gr: f64) -> f64 {
    if gr.abs() > INVALID_GR {
        INVALID_GR
    } else if (0.0..1.0).contains(&gr) {
        1.0
    } else if (-1.0..0.0).contains(&gr) {
        -1.0
    } else {
        gr
    }
}

/// `UpdateGR()`: glide ratio smoothed with a low-pass filter.
#[must_use]
pub fn update_gr(gr: f64, leg_distance: f64, height_above_leg: f64, filter_factor: f64) -> f64 {
    if leg_distance <= 0.0 {
        return gr;
    }

    let mut glide_angle = height_above_leg / leg_distance;
    if gr != INVALID_GR {
        glide_angle = low_pass_filter(1.0 / gr, glide_angle, filter_factor);
    }

    if glide_angle.abs() > 1.0 / INVALID_GR {
        limit_gr(1.0 / glide_angle)
    } else {
        INVALID_GR
    }
}

/// `Validity` quantises time stamps to 1/64 s.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn validity_stamp(t: f64) -> u64 {
    (t * 64.0) as u64
}

/// `GlideRatioComputer`
#[derive(Clone, Debug, Default)]
pub struct GlideRatioComputer {
    calculator: GlideRatioCalculator,
    initialised: bool,
    last_location: Option<GeoPoint>,
    /// Quantised (1/64 s) time stamp of the previous fix, see `Validity`.
    last_stamp: u64,
    last_altitude: f64,
    gr: f64,
    average_gr: AverageGlideRatio,
}

impl GlideRatioComputer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.initialised = false;
        self.last_location = None;
        self.last_stamp = 0;
        self.last_altitude = 0.0;
        self.gr = 0.0;
        self.average_gr = AverageGlideRatio::Unavailable;
    }

    pub fn set_min_distance(&mut self, min_distance: u32) {
        self.calculator.set_min_distance(min_distance);
    }

    #[must_use]
    pub const fn state(&self) -> GlideRatioOutput {
        GlideRatioOutput {
            gr: self.gr,
            average_gr: self.average_gr,
        }
    }

    /// Processes a new GPS fix and returns the updated glide ratio outputs.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn compute(
        &mut self,
        fix: Fix,
        flying: bool,
        circling: bool,
        window: AverageWindow,
    ) -> GlideRatioOutput {
        let q = validity_stamp(fix.timestamp);

        let Some(last_location) = self.last_location else {
            // Need two consecutive valid locations.
            self.reset();
            self.gr = INVALID_GR;
            self.last_location = Some(fix.location);
            self.last_stamp = q;
            self.last_altitude = fix.altitude;
            return self.state();
        };

        if q <= self.last_stamp {
            return self.state();
        }

        let distance_flown = fix.location.distance_to(last_location);
        self.gr = update_gr(
            self.gr,
            distance_flown,
            self.last_altitude - fix.altitude,
            0.1,
        );

        if flying && !circling {
            if !self.initialised {
                self.initialised = true;
                self.calculator.initialize(window);
            }
            // Match C++ `(int)` truncation semantics for average GR parity.
            self.calculator
                .add(distance_flown as i32 as u32, fix.altitude as i32);
            self.average_gr = self.calculator.calculate();
        } else {
            self.initialised = false;
        }

        self.last_location = Some(fix.location);
        self.last_stamp = q;
        self.last_altitude = fix.altitude;
        self.state()
    }
}
