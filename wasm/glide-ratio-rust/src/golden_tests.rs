// SPDX-License-Identifier: GPL-2.0-or-later
//! Golden master: replays `golden/golden.txt`, outputs of `XCSoar`'s C++
//! `GlideRatioComputer` recorded by `golden/regenerate.sh`, through
//! [`Engine::compute_from_fix`] and checks that the Rust engine matches.

use crate::engine::{AverageWindow, Engine, Output, Profile};
use crate::geo::{Fix, GeoPoint};

const GOLDEN: &str = include_str!("../golden/golden.txt");

/// Floating point outputs may differ by rounding (libm, compiler).
const TOLERANCE: f64 = 1e-6;

struct Scenario<'a> {
    name: &'a str,
    engine: Engine,
    fixes: usize,
    mismatches: usize,
    first_mismatch: Option<String>,
}

fn new_scenario(header: &str) -> Scenario<'_> {
    let mut words = header.split_whitespace();
    let name = words.next().expect("scenario name");
    let mut engine = Engine::new();
    // Same order as the generator: profile, then average, then takeoff.
    let mut settings: Vec<(&str, &str)> = words
        .map(|w| w.split_once('=').expect("key=value"))
        .collect();
    settings.sort_by_key(|(k, _)| {
        ["profile", "average", "takeoff"]
            .iter()
            .position(|o| o == k)
    });
    for (key, value) in settings {
        match key {
            "profile" => engine.set_profile(value.parse::<Profile>().expect("profile")),
            "average" => engine.set_average_window(
                AverageWindow::try_from(value.parse::<u32>().expect("average")).unwrap_or_default(),
            ),
            "takeoff" => engine.set_takeoff_speed(value.parse().expect("takeoff")),
            _ => panic!("unknown setting {key} in scenario {name}"),
        }
    }
    Scenario {
        name,
        engine,
        fixes: 0,
        mismatches: 0,
        first_mismatch: None,
    }
}

fn parse_f64(s: &str) -> f64 {
    s.parse().unwrap_or_else(|_| panic!("bad number {s:?}"))
}

fn parse_bool(s: &str) -> bool {
    match s {
        "0" => false,
        "1" => true,
        _ => panic!("bad boolean {s:?}"),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || (a - b).abs() <= TOLERANCE
}

/// Names and descriptions of the fields that differ, empty when equal.
fn diff(got: &Output, want: &Output) -> Vec<String> {
    let mut out = Vec::new();
    let mut num = |name: &str, g: f64, w: f64| {
        if !close(g, w) {
            out.push(format!(
                "{name}: got {g}, want {w} (diff {:e})",
                (g - w).abs()
            ));
        }
    };
    num("gr", got.gr, want.gr);
    num("averageGr", got.average_gr, want.average_gr);
    num("turnRate", got.turn_rate, want.turn_rate);
    for (name, g, w) in [
        ("circling", got.circling, want.circling),
        ("turning", got.turning, want.turning),
        ("flying", got.flying, want.flying),
        ("onGround", got.on_ground, want.on_ground),
    ] {
        if g != w {
            out.push(format!("{name}: got {g}, want {w}"));
        }
    }
    out
}

fn check_fix(scenario: &mut Scenario<'_>, line_no: usize, line: &str) {
    let f: Vec<&str> = line.split_whitespace().collect();
    assert_eq!(f.len(), 11, "line {line_no}: expected 11 fields");
    let fix = Fix {
        location: GeoPoint::new(parse_f64(f[0]), parse_f64(f[1])),
        altitude: parse_f64(f[2]),
        timestamp: parse_f64(f[3]),
    };
    let want = Output {
        gr: parse_f64(f[4]),
        average_gr: parse_f64(f[5]),
        circling: parse_bool(f[6]),
        turning: parse_bool(f[7]),
        turn_rate: parse_f64(f[8]),
        flying: parse_bool(f[9]),
        on_ground: parse_bool(f[10]),
    };
    let got = scenario.engine.compute_from_fix(fix);
    scenario.fixes += 1;
    let fields = diff(&got, &want);
    if !fields.is_empty() {
        scenario.mismatches += 1;
        scenario.first_mismatch.get_or_insert_with(|| {
            format!(
                "golden.txt:{line_no} (fix #{}, t={}): {}",
                scenario.fixes,
                fix.timestamp,
                fields.join("; ")
            )
        });
    }
}

#[test]
fn matches_cpp_golden_master() {
    let mut done: Vec<Scenario<'_>> = Vec::new();
    let mut current: Option<Scenario<'_>> = None;
    for (index, raw) in GOLDEN.lines().enumerate() {
        let line_no = index + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(header) = line.strip_prefix("@ ") {
            done.extend(current.take());
            current = Some(new_scenario(header));
        } else if line == "reset" {
            current
                .as_mut()
                .expect("reset before any scenario")
                .engine
                .reset();
        } else {
            check_fix(
                current.as_mut().expect("fix before any scenario"),
                line_no,
                line,
            );
        }
    }
    done.extend(current);

    assert!(
        done.len() >= 20,
        "golden.txt: only {} scenarios",
        done.len()
    );
    let total: usize = done.iter().map(|s| s.fixes).sum();
    let failures: Vec<String> = done
        .iter()
        .filter_map(|s| {
            s.first_mismatch.as_ref().map(|first| {
                format!(
                    "{}: {}/{} fixes differ, first at {first}",
                    s.name, s.mismatches, s.fixes
                )
            })
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {} scenarios differ from the C++ golden master ({total} fixes):\n  {}",
        failures.len(),
        done.len(),
        failures.join("\n  ")
    );
}
