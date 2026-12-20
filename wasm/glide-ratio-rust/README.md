# XCSoar glide ratio – Rust / WebAssembly

A Rust translation of XCSoar's glide-ratio logic, compiled to WebAssembly with wasm-bindgen.

Translated from the XCSoar repository (<https://github.com/XCSoar/XCSoar>), with paths relative to the repository root:

| Rust file         | C++ source                                                                                                                                          |
|-------------------|-----------------------------------------------------------------------------------------------------------------------------------------------------|
| `src/glide.rs`    | `src/Computer/GlideRatioComputer.cpp`, `src/Computer/GlideRatioCalculator.cpp`, `src/Math/LowPassFilter.hpp`                                        |
| `src/circling.rs` | `src/Computer/CirclingComputer.cpp` (`TurnRate`, `Turning`), `src/time/DeltaTime.cpp`                                                               |
| `src/flying.rs`   | `src/Computer/FlyingComputer.cpp`, `src/Computer/StateClock.hpp`                                                                                    |
| `src/geo.rs`      | `src/Geo/SimplifiedMath.cpp` (`DistanceBearingS`), `src/Geo/FAISphere.hpp` (R = 6371000 m), `src/Math/Angle.hpp` / `src/Math/Angle.cpp` (`AsDelta`) |

## Build

Requirements: Rust (rustup, with the `wasm32-unknown-unknown` target), `wasm-pack`,
`wasm-bindgen-cli` matching the pinned `wasm-bindgen` (0.2.100), Node.js.

```sh
./build.sh
```

Outputs (in `dist/`, git-ignored):

- `dist/web/` – ES module (`--target web`); needs to be served over http.
- `dist/node/` – CommonJS, used by `test.mjs`.
- `dist/bundle/glide_ratio_bundle.js` – classic script with the `.wasm`
  inlined (base64); works from `file://`: just open `index.html`.

If `cargo install wasm-bindgen-cli` fails on an old toolchain, use
`cargo install --locked wasm-bindgen-cli --version 0.2.100`.

## Tests

```sh
cargo test          # unit tests + golden master (no XCSoar or emscripten needed)
node test.mjs       # smoke test of the built wasm, via computeFromFix
```

### Golden master

`golden/golden.txt` holds the outputs of XCSoar's C++ code for 30 scenarios
(22 737 fixes): randomised flights for every profile and averaging window,
scripted edge cases (ground only, level flight, climb, thermals, takeoff and
landing, speeds near the takeoff threshold, dateline, high latitude, 4 s
fixes, repeated/backward timestamps and gaps, time warps, invalid fixes, `reset()`), and two real flights
from XCSoar's `test/data` (`0asljd01.igc`, `apf-bug554.igc`).
`src/golden_tests.rs` replays it through `computeFromFix` and requires
identical booleans and floats within 1e-6; on failure it reports, per
scenario, the first differing fix and field.

It is a characterisation test: it freezes XCSoar's behaviour, bugs included.
The scenario tests in `src/tests.rs` state the intended behaviour. To diverge
from XCSoar on purpose, change the code and the expected values together, in
a dedicated commit that says why.

#### Regenerating the golden master

Only on purpose (new scenarios, newer XCSoar): the expected values come from
XCSoar's own C++ code, compiled natively (no emscripten). Requirements: git,
a C++20 compiler (clang or gcc), Node.js.

1. Get XCSoar at the commit recorded in the header of `golden.txt`
   (`90eb018888`), or a newer one on purpose:

   ```sh
   git clone https://github.com/XCSoar/XCSoar.git /path/to/XCSoar
   git -C /path/to/XCSoar checkout 90eb018888
   ```

2. Apply [`golden/xcsoar/xcsoar.patch`](golden/xcsoar/xcsoar.patch). It makes
   the minimum step length of the average glide ratio configurable
   (`GlideRatioCalculator::SetMinDistance()`, forwarded by
   `GlideRatioComputer`); XCSoar hard-codes 3 m, the profiles use 1, 2 or 3 m:

   ```sh
   git -C /path/to/XCSoar apply "$PWD/golden/xcsoar/xcsoar.patch"
   ```

3. Run the generator:

   ```sh
   golden/regenerate.sh /path/to/XCSoar
   ```

   It compiles [`golden/xcsoar/golden_gen.cpp`](golden/xcsoar/golden_gen.cpp)
   (the wrapper) with XCSoar's `GlideRatioComputer`, `GlideRatioCalculator`,
   `CirclingComputer`, `FlyingComputer` and their geo/time dependencies,
   feeds it the scenarios written by [`golden/gen-inputs.mjs`](golden/gen-inputs.mjs)
   (the real flights are read from XCSoar's `test/data`), and rewrites
   `golden/golden.txt` with a header recording the XCSoar commit, the patch
   checksum and the compiler. It refuses to run if the patch is not applied.

4. Run `cargo test`, review `git diff golden/golden.txt` and commit it with
   the reason for the change.

The wrapper chains the computers like XCSoar (`FlyingComputer`, then
`CirclingComputer`, then `GlideRatioComputer`) and resets them on a time
warp like `GlideComputerAirData::FlightTimes()`. Ground speed and track are
derived from consecutive fixes with the same rules as
`Engine::compute_from_fix`, using XCSoar's `DistanceBearingS()`; this
derivation is ours, not XCSoar's (`BasicComputer` and
`GroundSpeedComputer` differ: track only after 1 m, speed through
`DeltaTime`). Invalid fixes are skipped as in the Rust engine: XCSoar
asserts on them. The track stays an `Angle`: converting it to degrees and back
is lossy in XCSoar (`RAD_TO_DEG` has 12 significant digits) and would flip
the sign of exact 180° turns.

## Usage

```html

<script src="dist/bundle/glide_ratio_bundle.js"></script>
<script>
    createGlideRatioModule().then((m) => {
        const c = new m.GlideRatioComputer();
        console.log(c.computeFromFix(46, 6, 2000, 1)); // gr: 999, averageGr: 0, ...
    });
</script>
```

or as ES module (served over http, e.g. `python3 -m http.server`):

```js
import init, {GlideRatioComputer} from "./dist/web/glide_ratio.js";

await init();
const c = new GlideRatioComputer();
```

API (timestamps in seconds, strictly increasing and > 0):

- `reset()`, `setAverageTime(15|30|60|90|120|180)` (else 60), `setTakeoffSpeed(mps)`
  (ignored unless finite and positive)
- `setProfile('glider'|'hangglider'|'paraglider')` – takeoff speed / window / min step:
  glider 10 m/s, 60 s, 3 m; hangglider 5 m/s, 60 s, 2 m; paraglider 3 m/s, 30 s, 1 m
- `computeFromFix(lat, lon, alt, t)` → `{gr, averageGr, circling, turning, turnRate, flying, onGround}`.
  Only a GPS fix is needed: ground speed and track are derived from the previous fix, and
  flying/circling are detected like XCSoar does (`FlyingComputer`, `CirclingComputer`).
  `turnRate` is in deg/s. A time warp (time going back by 3 minutes or more, or a gap
  above 4 hours) resets the flight like XCSoar's `GlideComputerAirData`, keeping the settings.
  A fix with a value that is not finite, or outside the globe, is ignored: the current
  outputs are returned and the state is left untouched.

XCSoar quirks are preserved: distance and altitude are truncated to integers in
`averageGr`, `gr` is 999 when invalid, `averageGr` is 0 when there is no data.

### Fix rate

XCSoar's computers expect about one fix per second, and so does this module:

- The averaging window counts accepted fixes, not seconds: "60 s" is 60 s only
  at 1 Hz (240 s with a fix every 4 s).
- Steps shorter than the profile's minimum (1, 2 or 3 m) or longer than 150 m
  are skipped by `averageGr`. At 10 Hz a glider at 25 m/s moves 2.5 m per fix,
  and with a fix every 5 s at 35 m/s it moves 175 m: in both cases `averageGr`
  stays 0.
- `gr` is low-pass filtered per fix, so its time constant scales with the
  fix interval.

Feed about one fix per second (e.g. drop or average faster fixes) for results
comparable with XCSoar.

`setAverageTime()` takes effect when the average restarts (after circling or
`reset()`); `setProfile()` changes the takeoff speed and minimum step at once
and overrides an earlier `setTakeoffSpeed()`.

## Differences vs. the C++ build

The golden master shows identical booleans and floating point differences
below 1e-6 (rounding). Not
translated (never reachable through this API): airspeed, AGL, engine noise,
release detection and the external flight-mode switch.

Deliberate differences, not covered by the golden master:

- The minimum step of `averageGr` depends on the profile (1, 2 or 3 m);
  XCSoar hard-codes 3 m (see `golden/xcsoar/xcsoar.patch`).
- Ground altitudes below sea level lower the takeoff speed high above the
  airfield too; XCSoar ignores ground altitudes below 0 m
  (`last_ground_altitude >= 0`).
- Fix time stamps are quantised to 1/64 s in 64 bits; XCSoar's `Validity` uses
  32 bits and would overflow with Unix time stamps (after about 776 days).
- The distance of nearly antipodal points is clamped to half the Earth's
  circumference; XCSoar's `EarthDistance()` returns NaN there.
- Invalid fixes are ignored (XCSoar asserts) and the takeoff speed must be
  finite and positive.

## License

Licensed under the GNU General Public License v2.0 or later
(`GPL-2.0-or-later`), matching XCSoar. See [LICENSE](LICENSE).
