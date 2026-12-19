// Rust/WASM build: same scenarios as wasm/glide-ratio/test.mjs
// (https://github.com/flyingtof/XCSoar, branch flyingtof-glide-ratio-wasm),
// but fed only with position, altitude and time through computeFromFix().
// Usage: node test.mjs   (after ./build.sh)
import { createRequire } from "module";
const m = createRequire(import.meta.url)("./dist/node/glide_ratio.js");
const D = Math.PI / 180;

// Simulated track: move at speed v (m/s) along heading trk (deg).
function step(s, v) {
  s.lat += v * Math.cos(s.trk * D) / 111320;
  s.lon += v * Math.sin(s.trk * D) / (111320 * Math.cos(s.lat * D));
}

// straight glide: ~111 m north per 0.001 deg lat, losing 10 m per step -> GR ~ 11
{
  const c = new m.GlideRatioComputer();
  let r;
  for (let i = 0; i < 40; i++) r = c.computeFromFix(46 + i * 0.001, 6, 2000 - i * 10, i + 1);
  console.log(r);
  if (!(r.gr > 9 && r.gr < 13 && r.averageGr > 9 && r.averageGr < 13)) throw new Error("unexpected glide ratio");
  if (!r.flying || r.circling) throw new Error("expected flying, not circling");
  console.log("OK glide");
}

// circling: straight north 30 s, then 6 deg/s turn for 40 s, then straight
{
  const c = new m.GlideRatioComputer();
  const s = { lat: 46, lon: 6, trk: 0 };
  let alt = 2000, r, modes = [];
  for (let t = 1; t <= 90; t++) {
    if (t > 30 && t <= 70) s.trk = (s.trk + 6) % 360;
    step(s, 25);
    alt -= 0.8;
    r = c.computeFromFix(s.lat, s.lon, alt, t);
    modes.push(r.circling);
  }
  console.log(r, "circling at t=20/60/90:", modes[19], modes[59], modes[89]);
  if (modes[19] || !modes[59] || modes[89]) throw new Error("circling detection failed");
  console.log("OK circling");
}

// flying: 20 s on ground, flight with a turn, then stopped (landing)
{
  const c = new m.GlideRatioComputer();
  const s = { lat: 46, lon: 6, trk: 0 };
  let alt = 500, st = {};
  for (let t = 1; t <= 300; t++) {
    const flyingPhase = t > 20 && t <= 150;
    if (t > 60 && t <= 100) s.trk = (s.trk + 6) % 360;
    step(s, flyingPhase ? 25 : 0);
    if (flyingPhase) alt -= 0.5;
    st[t] = c.computeFromFix(s.lat, s.lon, alt, t);
  }
  console.log("t=10", st[10].flying, "t=40", st[40].flying, "t=80", st[80].flying,
              st[80].circling, "t=140", st[140].flying, "t=300", st[300].flying, st[300].onGround);
  if (st[10].flying || !st[40].flying || !st[80].circling || !st[140].flying ||
      st[300].flying || !st[300].onGround) throw new Error("flying detection failed");
  console.log("OK flying");
}

// profiles: paraglider at 5 m/s ground speed is flying, glider is not
for (const [profile, expectFlying] of [["glider", false], ["paraglider", true]]) {
  const p = new m.GlideRatioComputer();
  p.setProfile(profile);
  let lat = 46, r;
  for (let t = 1; t <= 40; t++) {
    lat += 5 / 111320;
    r = p.computeFromFix(lat, 6, 1500 - t * 0.5, t);
  }
  console.log(profile, r.flying, r.averageGr);
  if (r.flying !== expectFlying) throw new Error("profile " + profile);
}
console.log("OK profiles");

// reset
{
  const a = new m.GlideRatioComputer();
  a.setAverageTime(15);
  for (let i = 0; i < 40; i++) a.computeFromFix(46 + i * 0.001, 6, 2000 - i * 10, i + 1);
  a.reset();
  const r0 = a.computeFromFix(46, 6, 2000, 1);
  if (r0.gr !== 999 || r0.averageGr !== 0) throw new Error("reset");
  console.log("OK reset");
}
