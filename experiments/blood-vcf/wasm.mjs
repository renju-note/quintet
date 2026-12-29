// Runs the given modules in turn on positions.txt: best and median time of a
// pass, the size, and the checksum, which must agree.
//   node wasm.mjs MODULE.wasm...
import { readFileSync } from "node:fs";
import { gzipSync } from "node:zlib";
import { basename } from "node:path";
const text = readFileSync(new URL("./positions.txt", import.meta.url));
const [ROUNDS, PASSES] = [25, 20];
const mods = process.argv.slice(2).map((path) => {
  const bytes = readFileSync(path);
  const module = new WebAssembly.Module(bytes);
  // quintet's module names wasm-bindgen's glue, which this never calls.
  const imports = {};
  for (const { module: m, name } of WebAssembly.Module.imports(module))
    (imports[m] ??= {})[name] = () => { throw new Error(`${m}.${name}`); };
  const ex = new WebAssembly.Instance(module, imports).exports;
  const ptr = ex.vcf_alloc ? ex.vcf_alloc(text.length) : ex.blood_alloc(text.length, 16);
  new Uint8Array(ex.memory.buffer).set(text, ptr);
  return { path, bytes, times: [], run: (n) => ex.vcf_run(ptr, text.length, n) };
});
for (const m of mods) m.sum = m.run(PASSES);
for (let r = 0; r < ROUNDS; r++)
  for (const m of mods) {
    const t = performance.now();
    m.run(PASSES);
    m.times.push(((performance.now() - t) * 1000) / PASSES);
  }
console.log("module".padEnd(28), "best_us median_us   bytes   gzip  checksum");
for (const m of mods) {
  m.times.sort((a, b) => a - b);
  const n = (x, w) => String(Math.round(x)).padStart(w);
  console.log(basename(m.path).padEnd(28), n(m.times[0], 7), n(m.times[ROUNDS >> 1], 9),
    n(m.bytes.length, 7), n(gzipSync(m.bytes).length, 6), "", BigInt.asUintN(64, m.sum).toString(16));
}
