// Generates dist/bundle/glide_ratio_bundle.js: the no-modules glue code with
// the .wasm inlined as base64, so it can be loaded with a plain <script> tag
// from file:// (no fetch of the .wasm needed).
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";

const js = readFileSync("dist/nomodules/glide_ratio.js", "utf8");
const wasm = readFileSync("dist/nomodules/glide_ratio_bg.wasm").toString("base64");

const out = `${js}
;(function (g) {
  var b64 = "${wasm}";
  var bin = atob(b64), bytes = new Uint8Array(bin.length);
  for (var i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  wasm_bindgen.initSync({ module: bytes });
  // same shape as the C++ build: createGlideRatioModule().then(m => new m.GlideRatioComputer())
  g.createGlideRatioModule = function () {
    return Promise.resolve({ GlideRatioComputer: wasm_bindgen.GlideRatioComputer });
  };
})(typeof globalThis !== "undefined" ? globalThis : window);
`;

mkdirSync("dist/bundle", { recursive: true });
writeFileSync("dist/bundle/glide_ratio_bundle.js", out);
