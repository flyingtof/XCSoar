// Writes the inputs of the golden master to stdout: scenarios (settings and
// GPS fixes), in the format read by golden/xcsoar/golden_gen.cpp, which
// adds XCSoar's outputs. Run by golden/regenerate.sh.
//
//   node golden/gen-inputs.mjs /path/to/XCSoar > inputs.txt
//
// The XCSoar checkout provides the real flights (test/data/*.igc).
import { readFileSync } from "fs";
import { join, resolve } from "path";

const xcsoarDir = resolve(process.argv[2] ?? ".");
const D = Math.PI / 180;

// ---------------------------------------------------------------------------
// Scenarios. Each is { name, settings, steps }, a step being a fix
// {lat, lon, alt, t} or "reset". Inputs are quantised (1e-7 deg, 0.01 m) so
// they are written exactly: the Rust test parses the very same doubles.

const q = (x, s) => Math.round(x * s) / s;
const fixOf = (lat, lon, alt, t) => ({ lat: q(lat, 1e7), lon: q(lon, 1e7), alt: q(alt, 100), t });

function rng(seed) { return () => (seed = (seed * 16807) % 2147483647) / 2147483647; }

// Randomised flight: on ground, then random speed, turns and vario.
function fuzz(seed, n, groundSteps = 60) {
  const rnd = rng(seed), steps = [];
  let lat = 46, lon = 6, trk = 0, alt = 800;
  for (let t = 1; t <= n; t++) {
    const v = t <= groundSteps ? 0 : 3 + rnd() * 30;
    trk = (trk + (rnd() < 0.3 ? 8 : 0) + rnd() * 3) % 360;
    lat += v * Math.cos(trk * D) / 111320;
    lon += v * Math.sin(trk * D) / (111320 * Math.cos(lat * D));
    alt += (rnd() - 0.55) * 3;
    steps.push(fixOf(lat, lon, alt, t));
  }
  return steps;
}

// Scripted flight: segments of [duration s, speed m/s, turn deg/s, vario m/s].
function scripted(segments, { lat = 46, lon = 6, alt = 1000, trk = 0, t0 = 1, dt = 1 } = {}) {
  const steps = [];
  let t = t0;
  for (const [dur, v, turn, vz] of segments) {
    for (let i = 0; i < dur; i += dt) {
      trk = (trk + turn * dt + 360) % 360;
      lat += v * dt * Math.cos(trk * D) / 111320;
      lon += v * dt * Math.sin(trk * D) / (111320 * Math.cos(lat * D));
      if (lon > 180) lon -= 360;
      alt += vz * dt;
      steps.push(fixOf(lat, lon, alt, t));
      t += dt;
    }
  }
  return steps;
}

// IGC B records -> fixes (GPS altitude, t = seconds since first fix + 1).
function igc(file) {
  const steps = [];
  let t0 = null, day = 0, last = null;
  for (const line of readFileSync(join(xcsoarDir, file), "latin1").split(/\r?\n/)) {
    const m = /^B(\d\d)(\d\d)(\d\d)(\d\d)(\d{5})([NS])(\d{3})(\d{5})([EW])[AV]([-\d]\d{4})([-\d]\d{4})/.exec(line);
    if (!m) continue;
    let s = (+m[1]) * 3600 + (+m[2]) * 60 + (+m[3]) + day;
    if (last !== null && s < last - 43200) { day += 86400; s += 86400; }
    last = s;
    if (t0 === null) t0 = s;
    const lat = (+m[4] + +m[5] / 60000) * (m[6] === "S" ? -1 : 1);
    const lon = (+m[7] + +m[8] / 60000) * (m[9] === "W" ? -1 : 1);
    steps.push(fixOf(lat, lon, +m[11], s - t0 + 1));
  }
  return steps;
}

const scenarios = [];
const add = (name, settings, steps) => scenarios.push({ name, settings, steps });

// Fuzz: every profile x three averaging windows.
let seed = 1;
for (const profile of ["glider", "paraglider", "hangglider"])
  for (const average of [15, 60, 180])
    add(`fuzz-${profile}-${average}`, { profile, average }, fuzz(seed++, 400));
// Remaining windows, an invalid one (-> 60), a custom takeoff speed, no settings.
for (const average of [30, 90, 120, 45])
  add(`fuzz-glider-${average}`, { profile: "glider", average }, fuzz(seed++, 400));
add("fuzz-takeoff-7", { profile: "glider", takeoff: 7 }, fuzz(seed++, 400));
add("fuzz-defaults", {}, fuzz(seed++, 400));

// Scripted edge cases.
add("ground-only", { profile: "glider" }, scripted([[300, 0, 0, 0]]));
add("level-flight", { profile: "glider" }, scripted([[30, 0, 0, 0], [200, 25, 0, 0]]));
add("climb-straight", { profile: "glider" }, scripted([[30, 0, 0, 0], [200, 25, 0, 1.5]]));
add("thermal-cycle", { profile: "glider" },
  scripted([[30, 0, 0, 0], [60, 28, 0, -1], [120, 22, 6, 2], [90, 30, 0, -1.2], [90, 22, -6, 1.5], [120, 30, 0, -1]]));
add("takeoff-landing", { profile: "paraglider" },
  scripted([[40, 0, 0, 0], [20, 4, 0, -0.3], [200, 10, 0, -1], [80, 10, 8, 0.5], [100, 10, 0, -1], [10, 2, 0, 0], [120, 0, 0, 0]]));
add("near-takeoff-speed", { profile: "hangglider" },
  scripted([[30, 0, 0, 0], [60, 4.9, 0, -0.2], [60, 5.1, 0, -0.2], [60, 4.5, 0, -0.2], [60, 6, 0, -0.5], [120, 0, 0, 0]]));
add("dateline-crossing", { profile: "glider" },
  scripted([[20, 0, 0, 0], [200, 30, 0, -1]], { lat: -16.5, lon: 179.97, trk: 90 }));
add("high-latitude", { profile: "glider" },
  scripted([[20, 0, 0, 0], [100, 25, 0, -1], [120, 25, 5, 1], [100, 25, 0, -1]], { lat: 78.2, lon: 15.6 }));
add("sparse-fixes-4s", { profile: "glider" },
  scripted([[40, 0, 0, 0], [400, 28, 0, -1], [200, 22, 6, 1.5], [200, 28, 0, -1]], { dt: 4 }));
{
  // Timestamp anomalies: repeated, gap, backwards.
  const s = scripted([[30, 0, 0, 0], [150, 25, 0, -1], [60, 22, 6, 1]]);
  const steps = s.slice(0, 100);
  steps.push({ ...s[100] }, { ...s[100] });             // repeated fix
  steps.push({ ...s[101], t: s[99].t });                // same time as earlier fix
  steps.push({ ...s[102], t: s[99].t - 5 });            // backwards
  for (const f of s.slice(103, 160)) steps.push(f);
  for (const f of s.slice(160)) steps.push({ ...f, t: f.t + 120 }); // 2 min gap
  add("time-anomalies", { profile: "glider" }, steps);
}
{
  // Invalid fixes (ignored), during a straight glide then in a thermal.
  const s = scripted([[30, 0, 0, 0], [100, 25, 0, -1], [60, 22, 6, 1]]);
  const bad = (f) => [
    { ...f, t: NaN }, { ...f, t: Infinity }, { ...f, t: -Infinity }, { ...f, alt: NaN },
    { ...f, lat: NaN }, { ...f, lon: Infinity }, { ...f, lat: 90.5 }, { ...f, lon: -180.5 },
  ];
  add("invalid-inputs", { profile: "glider" },
    [...s.slice(0, 80), ...bad(s[80]), ...s.slice(80, 150), ...bad(s[150]), ...s.slice(150)]);
}
{
  // Time warps: replay restarted without reset() (1 h back), then a 5 h gap,
  // then 60 s back (below the 3 min warp, above FlyingComputer's 20 s).
  const a = scripted([[30, 0, 0, 0], [3600, 25, 0, -0.1]]);
  const b = scripted([[30, 0, 0, 0], [200, 25, 0, -1], [60, 22, 6, 1]], { lat: 46.5 });
  const c = scripted([[20, 0, 0, 0], [100, 25, 0, -1]], { lat: 47, t0: b.at(-1).t + 5 * 3600 });
  const d = scripted([[60, 25, 0, -1]], { lat: 47.1, alt: 900, t0: c.at(-1).t - 60 });
  add("time-warps", { profile: "glider" }, [...a, ...b, ...c, ...d]);
}
{
  const a = scripted([[30, 0, 0, 0], [150, 25, 0, -1], [60, 22, 6, 1]]);
  const b = scripted([[20, 0, 0, 0], [100, 25, 0, -1]], { lat: 46.2, t0: a.at(-1).t + 10 });
  add("reset-mid-flight", { profile: "glider" }, [...a, "reset", ...b]);
}

// Real flights from XCSoar's test data.
add("igc-0asljd01", { profile: "glider" }, igc("test/data/0asljd01.igc"));
add("igc-apf-bug554", { profile: "glider" }, igc("test/data/apf-bug554.igc"));

// ---------------------------------------------------------------------------

const lines = [];
for (const { name, settings, steps } of scenarios) {
  const opts = Object.entries(settings).map(([k, v]) => ` ${k}=${v}`).join("");
  lines.push(`@ ${name}${opts}`);
  for (const f of steps) lines.push(f === "reset" ? "reset" : `${f.lat} ${f.lon} ${f.alt} ${f.t}`);
}
process.stdout.write(lines.join("\n") + "\n");
