// SPDX-License-Identifier: GPL-2.0-or-later
// Behavioural scenarios (what the engine should do) and edge cases.
// Parity with XCSoar's C++ code is checked by golden_tests.rs.

use std::f64::consts::PI;

use crate::engine::{AverageWindow, Engine, Output, Profile};
use crate::flying::FlyingComputer;
use crate::geo::{as_delta, distance_s, Fix, GeoPoint, REARTH};
use crate::glide::INVALID_GR;

const METERS_PER_DEG_LAT: f64 = 111_320.0;

fn fix(lat: f64, lon: f64, altitude: f64, timestamp: f64) -> Fix {
    Fix {
        location: GeoPoint::new(lat, lon),
        altitude,
        timestamp,
    }
}

fn advance(pos: &mut GeoPoint, track_deg: f64, speed_mps: f64) {
    let rad = track_deg.to_radians();
    pos.lat += speed_mps * rad.cos() / METERS_PER_DEG_LAT;
    pos.lon += speed_mps * rad.sin() / (METERS_PER_DEG_LAT * pos.lat.to_radians().cos());
}

#[test]
fn straight_glide() {
    let mut e = Engine::new();
    let mut result = Output::default();
    for i in 0..20 {
        let step = f64::from(i);
        result = e.compute(
            fix(46.0 + step * 0.001, 6.0, 2000.0 - step * 10.0, step + 1.0),
            true,
            false,
        );
    }
    assert!(result.gr > 10.9 && result.gr < 11.3, "gr={}", result.gr);
    assert!(
        result.average_gr > 11.5 && result.average_gr < 11.9,
        "avg={}",
        result.average_gr
    );
}

#[test]
fn circling_detection() {
    let mut e = Engine::new();
    let mut pos = GeoPoint::new(46.0, 6.0);
    let (mut trk, mut alt) = (0.0_f64, 2000.0_f64);
    let mut modes = Vec::with_capacity(90);
    for t in 1..=90 {
        if t > 30 && t <= 70 {
            trk = (trk + 6.0) % 360.0;
        }
        advance(&mut pos, trk, 25.0);
        alt -= 0.8;
        modes.push(
            e.compute_auto(fix(pos.lat, pos.lon, alt, f64::from(t)), trk, true)
                .circling,
        );
    }
    assert!(!modes[19] && modes[59] && !modes[89]);
}

#[test]
fn flying_detection() {
    let mut e = Engine::new();
    let mut pos = GeoPoint::new(46.0, 6.0);
    let (mut trk, mut alt) = (0.0_f64, 500.0_f64);
    let mut states = Vec::with_capacity(300);
    for t in 1..=300 {
        let flying_phase = t > 20 && t <= 150;
        let speed = if flying_phase { 25.0 } else { 0.0 };
        if t > 60 && t <= 100 {
            trk = (trk + 6.0) % 360.0;
        }
        advance(&mut pos, trk, speed);
        if flying_phase {
            alt -= 0.5;
        }
        states.push(e.compute_full(fix(pos.lat, pos.lon, alt, f64::from(t)), trk, speed));
    }
    assert!(!states[9].flying && states[39].flying && states[79].circling && states[139].flying);
    assert!(!states[299].flying && states[299].on_ground);
}

#[test]
fn profiles() {
    for (profile, expect) in [(Profile::Glider, false), (Profile::Paraglider, true)] {
        let mut e = Engine::new();
        e.set_profile(profile);
        let mut lat = 46.0;
        let mut result = Output::default();
        for t in 1..=40 {
            lat += 5.0 / METERS_PER_DEG_LAT;
            let tf = f64::from(t);
            result = e.compute_full(fix(lat, 6.0, 1500.0 - tf * 0.5, tf), 0.0, 5.0);
        }
        assert_eq!(result.flying, expect, "{profile:?}");
    }
}

#[test]
fn from_fix_matches_full() {
    // Fixes only: derived speed/track must detect flight and circling.
    let mut e = Engine::new();
    let mut pos = GeoPoint::new(46.0, 6.0);
    let (mut trk, mut alt) = (0.0_f64, 2000.0_f64);
    let mut result = Output::default();
    let mut circ = Vec::with_capacity(90);
    for t in 1..=90 {
        if t > 30 && t <= 70 {
            trk = (trk + 6.0) % 360.0;
        }
        advance(&mut pos, trk, 25.0);
        alt -= 0.8;
        result = e.compute_from_fix(fix(pos.lat, pos.lon, alt, f64::from(t)));
        circ.push(result.circling);
    }
    assert!(result.flying && !circ[19] && circ[59]);
}

#[test]
fn distance_matches_formula() {
    // 0.001 deg latitude = 6_371_000 * 0.001 * pi/180 m
    let d = distance_s(46.0, 6.0, 46.001, 6.0);
    assert!((d - 111.1949).abs() < 1e-3, "{d}");
}

#[test]
fn antipodal_distance_is_not_nan() {
    let d = distance_s(0.0, 0.0, 0.0, 180.0);
    assert!(d.is_finite());
    assert!((d - PI * REARTH).abs() < 1e-3, "{d}");
}

#[test]
fn as_delta_normalizes_to_half_open_pi() {
    assert!((as_delta(PI) - PI).abs() < 1e-12);
    assert!((as_delta(-PI) - PI).abs() < 1e-12);
    assert!((as_delta(3.0 * PI) - PI).abs() < 1e-12);
    assert!((as_delta(-2.5 * PI) - (-0.5 * PI)).abs() < 1e-12);
    assert!((as_delta(0.0)).abs() < 1e-12);
    assert!((as_delta(f64::NAN)).abs() < 1e-12);
    assert!((as_delta(f64::INFINITY)).abs() < 1e-12);
}

#[test]
fn flying_computer_default_matches_new() {
    let mut from_default = FlyingComputer::default();
    let mut from_new = FlyingComputer::new();
    for t in 1..=20 {
        let tf = f64::from(t);
        assert_eq!(
            from_default.compute(10.0, tf, -300.0, 0.0),
            from_new.compute(10.0, tf, -300.0, 0.0)
        );
    }
}

#[test]
fn negative_ground_altitude_tracks_flight_and_landing() {
    let mut fc = FlyingComputer::new();
    let mut state = fc.state();
    // Stationary below sea level (e.g. Dead Sea at -400 m).
    for t in 1..=15 {
        state = fc.compute(10.0, f64::from(t), -400.0, 0.0);
    }
    assert!(!state.flying && state.on_ground);
    // Climb above airfield: takeoff threshold drops when > 250 m AGL (-150 m).
    for t in 16..=30 {
        state = fc.compute(10.0, f64::from(t), 200.0, 8.0);
    }
    assert!(state.flying, "expected threshold reduction below sea level");
}

#[test]
fn unix_epoch_timestamps_do_not_saturate() {
    let mut e = Engine::new();
    let base = 1_700_000_000.0;
    let mut result = Output::default();
    for i in 0..20 {
        let step = f64::from(i);
        result = e.compute(
            fix(
                46.0 + step * 0.001,
                6.0,
                2000.0 - step * 10.0,
                base + step + 1.0,
            ),
            true,
            false,
        );
    }
    assert!(result.gr > 10.9 && result.gr < 11.3, "gr={}", result.gr);
    assert!(
        result.average_gr > 11.5 && result.average_gr < 11.9,
        "avg={}",
        result.average_gr
    );
}

#[test]
fn constant_altitude_reports_invalid_gr() {
    let mut e = Engine::new();
    let mut result = Output::default();
    for i in 0..10 {
        let step = f64::from(i);
        result = e.compute(
            fix(46.0 + step * 0.001, 6.0, 1000.0, step + 1.0),
            true,
            false,
        );
    }
    assert!((result.gr - INVALID_GR).abs() < 1e-12);
    assert!((result.average_gr - INVALID_GR).abs() < 1e-12);
}

#[test]
fn reset_clears_state_and_keeps_profile() {
    let mut e = Engine::new();
    e.set_profile(Profile::Paraglider);
    e.set_average_window(AverageWindow::S15);
    let mut lat = 46.0;
    for t in 1..=20 {
        lat += 5.0 / METERS_PER_DEG_LAT;
        let tf = f64::from(t);
        let _ = e.compute_from_fix(fix(lat, 6.0, 1500.0 - tf * 0.5, tf));
    }
    e.reset();
    let first = e.compute_from_fix(fix(46.0, 6.0, 1500.0, 1.0));
    assert!((first.gr - INVALID_GR).abs() < 1e-12);
    assert!((first.average_gr).abs() < 1e-12);
    assert!(!first.flying && !first.circling && !first.on_ground);

    // Paraglider takeoff speed (3 m/s) must still be active after reset.
    let mut result = first;
    for t in 2..=20 {
        lat += 5.0 / METERS_PER_DEG_LAT;
        let tf = f64::from(t);
        result = e.compute_from_fix(fix(lat, 6.0, 1500.0 - tf * 0.5, tf));
    }
    assert!(result.flying);
}

#[test]
fn profile_and_average_window_parsing() {
    assert_eq!("glider".parse::<Profile>(), Ok(Profile::Glider));
    assert_eq!("hangglider".parse::<Profile>(), Ok(Profile::HangGlider));
    assert_eq!("paraglider".parse::<Profile>(), Ok(Profile::Paraglider));
    assert_eq!("unknown".parse::<Profile>(), Err(()));

    assert_eq!(AverageWindow::try_from(15), Ok(AverageWindow::S15));
    assert_eq!(AverageWindow::try_from(30), Ok(AverageWindow::S30));
    assert_eq!(AverageWindow::try_from(60), Ok(AverageWindow::S60));
    assert_eq!(AverageWindow::try_from(90), Ok(AverageWindow::S90));
    assert_eq!(AverageWindow::try_from(120), Ok(AverageWindow::S120));
    assert_eq!(AverageWindow::try_from(180), Ok(AverageWindow::S180));
    assert_eq!(AverageWindow::try_from(42), Err(()));
}

/// Straight glide north at `speed` m/s losing `sink` m/s, one fix every
/// `dt` s; returns the last output and the last latitude.
fn glide_from_fix(
    e: &mut Engine,
    fixes: u32,
    (t0, dt): (f64, f64),
    lat0: f64,
    (speed, sink): (f64, f64),
) -> (Output, f64) {
    let mut result = Output::default();
    let mut lat = lat0;
    for i in 0..fixes {
        let elapsed = f64::from(i) * dt;
        lat += speed * dt / METERS_PER_DEG_LAT;
        result = e.compute_from_fix(fix(lat, 6.0, 2000.0 - elapsed * sink, t0 + elapsed));
    }
    (result, lat)
}

#[test]
fn backward_time_warp_resets_the_flight() {
    // E.g. a replay restarted without reset(): time goes back by one hour.
    let mut e = Engine::new();
    let (before, _) = glide_from_fix(&mut e, 4000, (1.0, 1.0), 46.0, (25.0, 2.0));
    assert!(before.flying);
    let first = e.compute_from_fix(fix(46.0, 6.0, 2000.0, 400.0));
    assert!((first.gr - INVALID_GR).abs() < 1e-12, "{first:?}");
    assert!(!first.flying && first.average_gr.abs() < 1e-12, "{first:?}");
    let (after, _) = glide_from_fix(&mut e, 60, (401.0, 1.0), 46.0, (25.0, 2.0));
    assert!(after.flying && !after.on_ground, "{after:?}");
    assert!((after.gr - 12.5).abs() < 0.2, "{after:?}");
}

#[test]
fn small_backward_step_does_not_reset() {
    let mut e = Engine::new();
    let (_, lat) = glide_from_fix(&mut e, 100, (1.0, 1.0), 46.0, (25.0, 2.0));
    // 10 s back: below every tolerance (FlyingComputer: 20 s, flight: 3 min).
    let back = e.compute_from_fix(fix(lat, 6.0, 1800.0, 90.0));
    assert!(back.flying && (back.gr - 12.5).abs() < 0.2, "{back:?}");
}

#[test]
fn flight_is_detected_again_after_a_short_backward_jump() {
    // 60 s back: FlyingComputer resets itself (20 s tolerance) but the
    // flight is not reset (3 min); speed must still be derived.
    let mut e = Engine::new();
    let (_, lat) = glide_from_fix(&mut e, 200, (1.0, 1.0), 46.0, (25.0, 2.0));
    let (result, _) = glide_from_fix(&mut e, 20, (140.0, 1.0), lat, (25.0, 2.0));
    assert!(result.flying && !result.on_ground, "{result:?}");
}

#[test]
fn gap_above_four_hours_resets_the_flight() {
    let mut e = Engine::new();
    let (_, lat) = glide_from_fix(&mut e, 100, (1.0, 1.0), 46.0, (25.0, 2.0));
    let first = e.compute_from_fix(fix(lat, 6.0, 1800.0, 100.0 + 5.0 * 3600.0));
    assert!((first.gr - INVALID_GR).abs() < 1e-12 && !first.flying, "{first:?}");
}

#[test]
fn invalid_fixes_are_ignored() {
    let bad_fixes = |lat: f64| {
        [
            fix(lat, 6.0, 1800.0, f64::NAN),
            fix(lat, 6.0, 1800.0, f64::INFINITY),
            fix(lat, 6.0, f64::NAN, 101.0),
            fix(f64::NAN, 6.0, 1800.0, 101.0),
            fix(lat, f64::NEG_INFINITY, 1800.0, 101.0),
            fix(91.0, 6.0, 1800.0, 101.0),
            fix(lat, 180.5, 1800.0, 101.0),
        ]
    };
    for index in 0..bad_fixes(0.0).len() {
        let mut e = Engine::new();
        let (before, lat) = glide_from_fix(&mut e, 100, (1.0, 1.0), 46.0, (25.0, 2.0));
        let bad_fix = bad_fixes(lat)[index];
        assert_eq!(e.compute_from_fix(bad_fix), before, "{bad_fix:?}");

        // Turning after the bad fix: circling is still detected.
        let mut pos = GeoPoint::new(lat, 6.0);
        let mut trk = 0.0_f64;
        let mut result = Output::default();
        for t in 101..=140 {
            trk = (trk + 6.0) % 360.0;
            advance(&mut pos, trk, 25.0);
            result = e.compute_from_fix(fix(pos.lat, pos.lon, 1800.0, f64::from(t)));
        }
        assert!(result.circling && result.turn_rate.is_finite(), "{bad_fix:?}: {result:?}");
        assert!(result.flying && result.gr.is_finite(), "{bad_fix:?}: {result:?}");
    }
}

#[test]
fn invalid_takeoff_speed_is_ignored() {
    for mps in [f64::NAN, f64::INFINITY, -1.0, 0.0] {
        let mut e = Engine::new();
        e.set_profile(Profile::Paraglider);
        e.set_takeoff_speed(mps);
        let (result, _) = glide_from_fix(&mut e, 40, (1.0, 1.0), 46.0, (5.0, 0.5));
        assert!(result.flying, "takeoff speed {mps} must keep 3 m/s");
    }
}
