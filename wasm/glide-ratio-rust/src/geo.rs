// SPDX-License-Identifier: GPL-2.0-or-later
//! Rust translation of `XCSoar` (<https://github.com/XCSoar/XCSoar>):
//! `src/Geo/SimplifiedMath.cpp` (`DistanceBearingS`), `src/Geo/FAISphere.hpp`
//! and the relevant parts of `src/Math/Angle.hpp` / `src/Math/Angle.cpp`.

use std::f64::consts::PI;

/// `FAISphere::REARTH` (metres).
pub const REARTH: f64 = 6_371_000.0;

/// Geographic position in degrees (WGS84).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeoPoint {
    pub lat: f64,
    pub lon: f64,
}

impl GeoPoint {
    #[must_use]
    pub const fn new(lat: f64, lon: f64) -> Self {
        Self { lat, lon }
    }

    /// Great-circle distance in metres, matching `GeoPoint::DistanceS`.
    /// Like the C++ code, latitude/longitude differences are not normalised
    /// before taking the half-angle sine.
    #[must_use]
    pub fn distance_to(self, other: Self) -> f64 {
        distance_s(self.lat, self.lon, other.lat, other.lon)
    }

    /// Initial bearing in degrees `[0, 360)` toward `other`, matching the
    /// bearing part of `DistanceBearingS`.
    #[must_use]
    pub fn bearing_to(self, other: Self) -> f64 {
        bearing_s(self.lat, self.lon, other.lat, other.lon)
    }
}

/// A timestamped GPS fix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fix {
    pub location: GeoPoint,
    pub altitude: f64,
    pub timestamp: f64,
}

impl Fix {
    /// Finite values and a position on the globe (`GeoPoint::IsValid()`).
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.location.lat.abs() <= 90.0
            && self.location.lon.abs() <= 180.0
            && self.altitude.is_finite()
            && self.timestamp.is_finite()
    }
}

/// Great-circle distance in metres, same formula as `GeoPoint::DistanceS`.
/// Like the C++ code, the latitude/longitude differences are not
/// normalised before taking the half-angle sine.
#[must_use]
pub fn distance_s(lat1_deg: f64, lon1_deg: f64, lat2_deg: f64, lon2_deg: f64) -> f64 {
    let lat1 = lat1_deg.to_radians();
    let lat2 = lat2_deg.to_radians();
    let dlon = lon2_deg.to_radians() - lon1_deg.to_radians();

    let s1 = ((lat2 - lat1) * 0.5).sin();
    let s2 = (dlon * 0.5).sin();
    let a = s1 * s1 + lat1.cos() * lat2.cos() * s2 * s2;

    // EarthDistance(): acos(1 - 2a), clamped to [0, pi]
    let angle = if a <= 0.0 {
        0.0
    } else if a >= 1.0 {
        PI
    } else {
        (1.0 - 2.0 * a).acos()
    };
    angle * REARTH
}

/// `Angle::AsDelta()`: normalise to `(-pi, pi]`.
#[must_use]
pub fn as_delta(value: f64) -> f64 {
    if !value.is_normal() {
        return 0.0;
    }
    let two_pi = 2.0 * PI;
    let normalized = value.rem_euclid(two_pi);
    if normalized > PI {
        normalized - two_pi
    } else {
        normalized
    }
}

/// Initial bearing in degrees `[0, 360)` from point 1 to point 2, same
/// formula as the bearing part of `DistanceBearingS`.
#[must_use]
pub fn bearing_s(lat1_deg: f64, lon1_deg: f64, lat2_deg: f64, lon2_deg: f64) -> f64 {
    let lat1 = lat1_deg.to_radians();
    let lat2 = lat2_deg.to_radians();
    let dlon = lon2_deg.to_radians() - lon1_deg.to_radians();

    let y = dlon.sin() * lat2.cos();
    let x = lat1.cos() * lat2.sin() - lat1.sin() * lat2.cos() * dlon.cos();
    if x == 0.0 && y == 0.0 {
        return 0.0;
    }
    let deg = y.atan2(x).to_degrees();
    if deg < 0.0 {
        deg + 360.0
    } else {
        deg
    }
}
