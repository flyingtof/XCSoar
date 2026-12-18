// SPDX-License-Identifier: GPL-2.0-or-later
// Rust translation of XCSoar Geo/SimplifiedMath.cpp (DistanceBearingS),
// Geo/FAISphere.hpp and the relevant parts of Math/Angle.

use std::f64::consts::PI;

/// FAISphere::REARTH (metres)
pub const REARTH: f64 = 6371000.0;

/// Great-circle distance in metres, same formula as `GeoPoint::DistanceS`.
/// Like the C++ code, the latitude/longitude differences are not
/// normalised before taking the half-angle sine.
pub fn distance_s(lat1_deg: f64, lon1_deg: f64, lat2_deg: f64, lon2_deg: f64) -> f64 {
    let lat1 = lat1_deg.to_radians();
    let lat2 = lat2_deg.to_radians();
    let dlon = lon2_deg.to_radians() - lon1_deg.to_radians();

    let s1 = ((lat2 - lat1) * 0.5).sin();
    let s2 = (dlon * 0.5).sin();
    let a = s1 * s1 + lat1.cos() * lat2.cos() * s2 * s2;

    // EarthDistance(): acos(1 - 2a), clamped at zero
    let angle = if a <= 0.0 { 0.0 } else { (1.0 - 2.0 * a).acos() };
    angle * REARTH
}

/// `Angle::AsDelta()`: normalise to (-pi, pi].
pub fn as_delta(value: f64) -> f64 {
    if !value.is_normal() {
        return 0.0;
    }
    let mut v = value;
    while v <= -PI {
        v += 2.0 * PI;
    }
    while v > PI {
        v -= 2.0 * PI;
    }
    v
}

/// Initial bearing in degrees (0..360) from point 1 to point 2, same
/// formula as the bearing part of `DistanceBearingS`.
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
    if deg < 0.0 { deg + 360.0 } else { deg }
}
