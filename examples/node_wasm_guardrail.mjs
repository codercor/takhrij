// Runnable zero-dependency Node.js ESM guardrail using takhrij's WebAssembly bundle.
// Usage (from repo root): node examples/node_wasm_guardrail.mjs

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import init, {
  ask_v2,
  lookup_hadith_all,
  lookup_quran,
  v2_bundle_info,
  verify_answer_v2,
  verify_text,
} from "../web/pkg/takhrij_wasm.js";

const wasmBytes = readFileSync(new URL("../web/pkg/takhrij_wasm_bg.wasm", import.meta.url));
await init({ module_or_path: wasmBytes });

// 1. Guardrail against citation mismatches / corrupted scripture
const bad = verify_text("Quran 2:255: قُلْ هُوَ ٱللَّهُ أَحَدٌ");
assert.equal(bad.verdict, "flagged");
assert.ok(bad.diagnostics.some((d) => d.code === "QUR-REF-MISMATCH"));

const good = verify_text("Quran 112:1: قُلْ هُوَ ٱللَّهُ أَحَدٌ");
assert.equal(good.verdict, "verified");

// 2. Grounding lookups (verbatim Quran + edition-aware Sahih Muslim sub-numbers)
const ayatKursi = lookup_quran(2, 255);
assert.equal(ayatKursi.verse.surah, 2);
assert.equal(ayatKursi.verse.ayah, 255);

const muslim2699 = lookup_hadith_all("muslim", "2699", "default");
assert.equal(muslim2699.count, 2);
assert.deepEqual(
  muslim2699.records.map((r) => r.arabic_number),
  ["2699.01", "2699.02"],
);

// 3. Cross-lingual V2 reference lookup + deterministic cryptographic replay check
const req = {
  schema_version: 2,
  question: "البقرة ٢:١٨٣",
  input_locale: "ar",
  output_locale: "en",
  previous_topic: null,
};
const report = ask_v2(req);
assert.equal(report.status, "answered");
assert.equal(report.mode, "reference");

const replay = verify_answer_v2(req, report);
assert.equal(replay.verified, true);
assert.equal(replay.code, "ok");

// 4. Inspect active production bundle provenance
const info = v2_bundle_info();
assert.equal(info.bundle_kind, "production");
assert.equal(info.rules_version, "2.7.0");

console.log(
  `NODE_WASM_GUARDRAIL_OK bad=${bad.verdict} good=${good.verdict} muslim_2699_count=${muslim2699.count} mode=${report.mode} bundle=${info.bundle_sha256.slice(0, 12)} rules=${info.rules_version}`,
);
