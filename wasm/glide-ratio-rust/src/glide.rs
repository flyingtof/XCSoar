// SPDX-License-Identifier: GPL-2.0-or-later
// Rust translation of Computer/GlideRatioCalculator.cpp and
// Computer/GlideRatioComputer.cpp.

use crate::geo::distance_s;

pub const INVALID_GR: f64 = 999.0;
/// over this, show INVALID_GR
const MAXEFFICIENCYSHOW: f64 = 200.0;

/// Math/LowPassFilter.hpp
pub fn low_pass_filter(y_last: f64, x_in: f64, fact: f64) -> f64 {
    (1.0 - fact) * y_last + fact * x_in
}

#[derive(Clone, Copy, Default)]
struct Record {
    distance: u32,
    altitude: i32,
}

/// GlideRatioCalculator: rotary buffer of (distance, altitude) steps.
#[derive(Clone)]
pub struct GlideRatioCalculator {
    records: [Record; 180],
    totaldistance: u32,
    /// `unsigned short` in C++, initialised to -1 (65535)
    start: u16,
    size: u16,
    valid: bool,
    pub min_distance: u32,
}

impl GlideRatioCalculator {
    pub fn new() -> Self {
        Self {
            records: [Record::default(); 180],
            totaldistance: 0,
            start: u16::MAX,
            size: 60,
            valid: false,
            min_distance: 3,
        }
    }

    /// `average_seconds` is one of 15, 30, 60, 90, 120, 180
    pub fn initialize(&mut self, average_seconds: u16) {
        self.totaldistance = 0;
        self.start = u16::MAX;
        self.size = average_seconds;
        self.valid = false;
    }

    pub fn add(&mut self, distance: u32, altitude: i32) {
        if distance < self.min_distance || distance > 150 {
            // just ignore, no need to reset rotary
            return;
        }

        self.start = self.start.wrapping_add(1);
        if self.start >= self.size {
            self.start = 0;
            self.valid = true; // flag for a full usable buffer
        }

        let s = self.start as usize;
        // need to fill up buffer before starting to empty it
        if self.valid {
            self.totaldistance = self.totaldistance.wrapping_sub(self.records[s].distance);
        }
        self.totaldistance = self.totaldistance.wrapping_add(distance);
        self.records[s] = Record { distance, altitude };
    }

    /// returns 0 if invalid, 999 if too high
    pub fn calculate(&self) -> f64 {
        if self.start >= self.size {
            return 0.0;
        }

        let bcold = if !self.valid {
            if self.start == 0 {
                return 0.0; // unavailable
            }
            0
        } else if self.start < self.size - 1 {
            self.start + 1
        } else {
            0
        };

        let altdiff = self.records[bcold as usize]
            .altitude
            .wrapping_sub(self.records[self.start as usize].altitude);
        if altdiff == 0 {
            return INVALID_GR; // infinitum
        }

        let mut eff = self.totaldistance as f64 / altdiff as f64;
        if eff > MAXEFFICIENCYSHOW {
            eff = INVALID_GR;
        }
        eff
    }
}

impl Default for GlideRatioCalculator {
    fn default() -> Self {
        Self::new()
    }
}

/// limit to reasonable values
fn limit_gr(gr: f64) -> f64 {
    if gr.abs() > INVALID_GR {
        return INVALID_GR;
    }
    if (0.0..1.0).contains(&gr) {
        return 1.0;
    }
    if gr < 0.0 && gr > -1.0 {
        return -1.0;
    }
    gr
}

/// `UpdateGR()`: glide ratio smoothed with a low pass filter.
pub fn update_gr(gr: f64, leg_distance: f64, height_above_leg: f64, filter_factor: f64) -> f64 {
    if leg_distance <= 0.0 {
        return gr;
    }

    let mut glideangle = height_above_leg / leg_distance;
    if gr != INVALID_GR {
        glideangle = low_pass_filter(1.0 / gr, glideangle, filter_factor);
    }

    if glideangle.abs() > 1.0 / INVALID_GR {
        limit_gr(1.0 / glideangle)
    } else {
        INVALID_GR
    }
}

/// GlideRatioComputer
#[derive(Clone)]
pub struct GlideRatioComputer {
    calculator: GlideRatioCalculator,
    initialised: bool,
    /// (lat, lon) of the previous fix, `None` = location not available
    last_location: Option<(f64, f64)>,
    /// quantised (1/64 s) time stamp of the previous fix, see `Validity`
    last_stamp: u32,
    last_altitude: f64,
}

/// Validity quantises time stamps to 1/64 s
pub fn validity_stamp(t: f64) -> u32 {
    (t * 64.0) as u32
}

impl GlideRatioComputer {
    pub fn new() -> Self {
        Self {
            calculator: GlideRatioCalculator::new(),
            initialised: false,
            last_location: None,
            last_stamp: 0,
            last_altitude: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.initialised = false;
        self.last_location = None;
        self.last_stamp = 0;
    }

    pub fn set_min_distance(&mut self, d: u32) {
        self.calculator.min_distance = d;
    }

    /// Returns `Some((gr, average_gr))` updates; mutates the two outputs in place.
    #[allow(clippy::too_many_arguments)]
    pub fn compute(
        &mut self,
        lat: f64,
        lon: f64,
        altitude: f64,
        stamp: f64,
        flying: bool,
        circling: bool,
        average_seconds: u16,
        gr: &mut f64,
        average_gr: &mut f64,
    ) {
        let q = validity_stamp(stamp);

        if self.last_location.is_none() {
            // need two consecutive valid locations
            self.reset();
            *gr = INVALID_GR;
            *average_gr = 0.0;

            self.last_location = Some((lat, lon));
            self.last_stamp = q;
            self.last_altitude = altitude;
            return;
        }

        if q <= self.last_stamp {
            return; // location not modified
        }

        let (llat, llon) = self.last_location.unwrap();
        let distance_flown = distance_s(lat, lon, llat, llon);

        *gr = update_gr(*gr, distance_flown, self.last_altitude - altitude, 0.1);

        if flying && !circling {
            if !self.initialised {
                self.initialised = true;
                self.calculator.initialize(average_seconds);
            }
            // (int) casts truncate in C++
            self.calculator
                .add(distance_flown as i32 as u32, altitude as i32);
            *average_gr = self.calculator.calculate();
        } else {
            self.initialised = false;
        }

        self.last_location = Some((lat, lon));
        self.last_stamp = q;
        self.last_altitude = altitude;
    }
}

impl Default for GlideRatioComputer {
    fn default() -> Self {
        Self::new()
    }
}
