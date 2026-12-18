// Optional: fuzz-compare the Rust build with the C++/emscripten build.
// The C++ build takes track and ground speed as input, so they are derived
// here from consecutive fixes the same way computeFromFix() does.
//   CPP_DIST=/path/to/wasm/glide-ratio/dist/glide_ratio.js node compare-cpp.mjs
import { createRequire } from "module";
const req = createRequire(import.meta.url);
const D = Math.PI / 180;
const R = req("./dist/node/glide_ratio.js");
const C = await req(process.env.CPP_DIST ?? "../glide-ratio/dist/glide_ratio.js")();
let maxd = 0, mism = 0, n = 0;
let seed = 1; const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
for (const prof of ["glider", "paraglider", "hangglider"]) for (const avg of [15, 60, 180]) {
  const a = new R.GlideRatioComputer(), b = new C.GlideRatioComputer();
  a.setProfile(prof); b.setProfile(prof); a.setAverageTime(avg); b.setAverageTime(avg);
  let lat = 46, lon = 6, trk = 0, alt = 800, prev = null, dtrk = 0;
  for (let t = 1; t <= 1500; t++) {
    const v = t < 100 ? 0 : 3 + rnd() * 30;
    trk = (trk + (rnd() < 0.3 ? 8 : 0) + rnd() * 3) % 360;
    lat += v * Math.cos(trk * Math.PI / 180) / 111320;
    lon += v * Math.sin(trk * Math.PI / 180) / (111320 * Math.cos(lat * Math.PI / 180));
    alt += (rnd() - 0.55) * 3;
    let sp = 0;
    if (prev) {
      const [pl, po] = [prev[0] * D, prev[1] * D], [l, o] = [lat * D, lon * D];
      const h = Math.sin((l - pl) / 2) ** 2 + Math.cos(pl) * Math.cos(l) * Math.sin((o - po) / 2) ** 2;
      const d = Math.acos(1 - 2 * h) * 6371000;
      sp = d;
      if (d > 0) {
        const yy = Math.sin(o - po) * Math.cos(l);
        const xx = Math.cos(pl) * Math.sin(l) - Math.sin(pl) * Math.cos(l) * Math.cos(o - po);
        dtrk = (Math.atan2(yy, xx) / D + 360) % 360;
      }
    }
    prev = [lat, lon];
    const x = a.computeFromFix(lat, lon, alt, t), y = b.computeFull(lat, lon, alt, dtrk, sp, t);
    for (const k of Object.keys(y)) {
      if (!(k in x)) continue;
      n++;
      if (typeof y[k] === "boolean") { if (x[k] !== y[k]) mism++; }
      else maxd = Math.max(maxd, Math.abs(x[k] - y[k]));
    }
  }
}
console.log({ compared: n, boolMismatches: mism, maxAbsDiff: maxd });
if (mism || maxd > 1e-6) process.exit(1);
