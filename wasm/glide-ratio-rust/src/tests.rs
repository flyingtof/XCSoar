// Same scenarios as wasm/glide-ratio/test.mjs of the C++ build.

use crate::engine::Engine;

#[test]
fn straight_glide() {
    let mut e = Engine::new();
    let mut r = Default::default();
    for i in 0..20 {
        r = e.compute(46.0 + i as f64 * 0.001, 6.0, 2000.0 - i as f64 * 10.0, true, false, (i + 1) as f64);
    }
    assert!(r.gr > 10.9 && r.gr < 11.3, "gr={}", r.gr);
    assert!(r.average_gr > 11.5 && r.average_gr < 11.9, "avg={}", r.average_gr);
}

#[test]
fn circling_detection() {
    let mut e = Engine::new();
    let (mut lat, mut lon, mut trk, mut alt) = (46.0f64, 6.0f64, 0.0f64, 2000.0f64);
    let mut modes = vec![];
    for t in 1..=90 {
        if t > 30 && t <= 70 {
            trk = (trk + 6.0) % 360.0;
        }
        let rad = trk.to_radians();
        let v = 25.0;
        lat += v * rad.cos() / 111320.0;
        lon += v * rad.sin() / (111320.0 * lat.to_radians().cos());
        alt -= 0.8;
        modes.push(e.compute_auto(lat, lon, alt, trk, true, t as f64).circling);
    }
    assert!(!modes[19] && modes[59] && !modes[89]);
}

#[test]
fn flying_detection() {
    let mut e = Engine::new();
    let (mut lat, mut lon, mut trk, mut alt) = (46.0f64, 6.0f64, 0.0f64, 500.0f64);
    let mut st = vec![Default::default(); 301];
    for t in 1..=300usize {
        let phase = t > 20 && t <= 150;
        let v = if phase { 25.0 } else { 0.0 };
        if t > 60 && t <= 100 {
            trk = (trk + 6.0) % 360.0;
        }
        let rad = trk.to_radians();
        lat += v * rad.cos() / 111320.0;
        lon += v * rad.sin() / (111320.0 * lat.to_radians().cos());
        if phase {
            alt -= 0.5;
        }
        st[t] = e.compute_full(lat, lon, alt, trk, v, t as f64);
    }
    assert!(!st[10].flying && st[40].flying && st[80].circling && st[140].flying);
    assert!(!st[300].flying && st[300].on_ground);
}

#[test]
fn profiles() {
    for (profile, expect) in [("glider", false), ("paraglider", true)] {
        let mut e = Engine::new();
        e.set_profile(profile);
        let mut lat = 46.0;
        let mut r = Default::default();
        for t in 1..=40 {
            lat += 5.0 / 111320.0;
            r = e.compute_full(lat, 6.0, 1500.0 - t as f64 * 0.5, 0.0, 5.0, t as f64);
        }
        assert_eq!(r.flying, expect, "{profile}");
    }
}

#[test]
fn from_fix_matches_full() {
    // fixes only: derived speed/track must detect flight and circling
    let mut e = Engine::new();
    let (mut lat, mut lon, mut trk, mut alt) = (46.0f64, 6.0f64, 0.0f64, 2000.0f64);
    let mut last = Default::default();
    let mut circ = vec![];
    for t in 1..=90 {
        if t > 30 && t <= 70 {
            trk = (trk + 6.0) % 360.0;
        }
        let rad = trk.to_radians();
        lat += 25.0 * rad.cos() / 111320.0;
        lon += 25.0 * rad.sin() / (111320.0 * lat.to_radians().cos());
        alt -= 0.8;
        last = e.compute_from_fix(lat, lon, alt, t as f64);
        circ.push(last.circling);
    }
    assert!(last.flying && !circ[19] && circ[59]);
}

#[test]
fn distance_matches_formula() {
    // 0.001 deg latitude = 6371000 * 0.001 * pi/180 m
    let d = crate::geo::distance_s(46.0, 6.0, 46.001, 6.0);
    assert!((d - 111.1949).abs() < 1e-3, "{d}");
}
