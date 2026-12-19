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
cargo test          # unit tests (same scenarios as wasm/glide-ratio/test.mjs)
node test.mjs       # same scenarios against the built wasm, via computeFromFix
CPP_DIST=/path/to/XCSoar/wasm/glide-ratio/dist/glide_ratio.js node compare-cpp.mjs  # optional fuzz comparison with the C++ build
```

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
- `setProfile('glider'|'hangglider'|'paraglider')` – takeoff speed / window / min step:
  glider 10 m/s, 60 s, 3 m; hangglider 5 m/s, 60 s, 2 m; paraglider 3 m/s, 30 s, 1 m
- `computeFromFix(lat, lon, alt, t)` → `{gr, averageGr, circling, turning, turnRate, flying, onGround}`.
  Only a GPS fix is needed: ground speed and track are derived from the previous fix, and
  flying/circling are detected like XCSoar does (`FlyingComputer`, `CirclingComputer`).
  `turnRate` is in deg/s.

XCSoar quirks are preserved: distance and altitude are truncated to integers in
`averageGr`, `gr` is 999 when invalid, `averageGr` is 0 when there is no data.

## Differences vs. the C++ build

Fuzz comparison over 94 500 output values (3 profiles × 3 averaging windows ×
1500 s of randomised flight) gives identical booleans and a maximum absolute
difference of ~5e-9 (floating point rounding; the C++ build is fed track and ground speed derived in JS from the same
fixes). Not
translated (never reachable through this API): airspeed, AGL, engine noise,
release detection and the external flight-mode switch.

## License

Licensed under the GNU General Public License v2.0 or later
(`GPL-2.0-or-later`), matching XCSoar. See [LICENSE](LICENSE).
