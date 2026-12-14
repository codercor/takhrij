// Exercise the actual browser binary offline. Run after wasm-pack builds web/pkg.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import init, { ask_question, ask_followup, list_questions, verify_answer, verify_text } from "../web/pkg/takhrij_wasm.js";

const read = (path) => readFileSync(new URL("../" + path, import.meta.url));
await init({ module_or_path: read("web/pkg/takhrij_wasm_bg.wasm") });

let cases = 0;
for (const name of ["dataset", "adversarial"]) {
  for (const line of read("bench/" + name + ".jsonl").toString().split(/\r?\n/).filter(Boolean)) {
    const row = JSON.parse(line);
    const { verdict, diagnostics } = verify_text(row.text);
    const codes = diagnostics.map((d) => d.code);
    assert.equal(verdict, row.expected, row.id);
    for (const code of row.expected_codes ?? []) assert.ok(codes.includes(code), row.id);
    for (const code of row.forbidden_codes ?? []) assert.ok(!codes.includes(code), row.id);
    if (row.expected_ref_contains) {
      assert.ok(diagnostics.some((d) => d.reference?.includes(row.expected_ref_contains)), row.id);
    }
    if (row.expected_advisory_id) {
      assert.ok(diagnostics.some((d) => d.advisory_id === row.expected_advisory_id), row.id);
    }
    cases++;
  }
}

const examples = list_questions();
assert.ok(examples.length > 0);
for (const q of examples) {
  const report = ask_question(q);
  assert.equal(report.status, "answered", q);
  assert.ok(report.evidence.length > 0, q);
  assert.deepEqual(report, ask_question(q), q);
  assert.equal(verify_answer(q, report), true, q);
  for (const { anchor, evidence_index } of report.claims) {
    const ref = report.evidence[evidence_index];
    assert.ok(anchor && (ref.translation_tr ?? ref.arabic).includes(anchor), q);
  }
}
for (const q of ["Ben hastayken oruç tutmalı mıyım?", "Buhari 13 meali", "Bakara 112:1"]) {
  const report = ask_question(q);
  assert.equal(report.status, "abstained", q);
  assert.deepEqual(report.evidence, [], q);
  assert.equal(verify_answer(q, report), false, q);
}

const followup = "Peki bununla ilgili hadis var mı?";
const report = ask_followup(followup, "giybet");
assert.equal(report.status, "answered");
assert.equal(verify_answer(followup, report, "giybet"), true);
assert.equal(verify_answer(followup, report, "kardeslik"), false);
assert.equal(verify_answer(followup, report), false);
for (const change of [
  v => v.answer_tr += " ...",
  v => v.claims[0].anchor = "changed",
  v => v.evidence[0].arabic = "",
]) {
  const altered = structuredClone(report);
  change(altered);
  assert.equal(verify_answer(followup, altered, "giybet"), false);
}
for (const change of [
  v => { v.answer_tr = "changed"; v.toJSON = () => report; },
  v => v.reason = NaN,
  v => delete v.reason,
  v => delete v.evidence[0],
  v => v.suggestions = v,
]) {
  const altered = structuredClone(report);
  change(altered);
  assert.throws(() => verify_answer(followup, altered, "giybet"));
}

// Supply the CLI path to compare the entire wire report across native and
// browser builds, including abstentions, context, suggestions and ordering.
if (process.argv[2]) {
  const requests = examples.map(question => ({ question }));
  for (const name of ["questions.tr", "questions-holdout.tr"]) {
    for (const line of read("bench/" + name + ".jsonl").toString().trim().split(/\r?\n/)) {
      const { question, previous_topic } = JSON.parse(line);
      requests.push({ question, previous_topic });
    }
  }
  requests.push({ question: followup, previous_topic: "giybet" });
  const calls = [
    { id: 0, method: "initialize", params: { protocolVersion: "2025-11-25", capabilities: {}, clientInfo: {name: "parity", version: "1"} } },
    { method: "notifications/initialized" },
    ...requests.map((args, i) => ({ id: i + 1, method: "tools/call", params: { name: "takhrij_ask", arguments: args } })),
  ];
  const input = calls.map(call => JSON.stringify({ jsonrpc: "2.0", ...call })).join("\n") + "\n";
  const native = spawnSync(process.argv[2], ["mcp"], { input, encoding: "utf8", maxBuffer: 16 * 1024 * 1024 });
  assert.equal(native.status, 0, native.stderr);
  const responses = native.stdout.trim().split(/\r?\n/).map(line => JSON.parse(line)).slice(1);
  assert.equal(responses.length, requests.length);
  for (const [i, { question, previous_topic }] of requests.entries()) {
    const browser = previous_topic ? ask_followup(question, previous_topic) : ask_question(question);
    assert.equal(responses[i].id, i + 1);
    assert.deepEqual(browser, JSON.parse(responses[i].result.content[0].text), question);
    assert.equal(verify_answer(question, browser, previous_topic), browser.status === "answered", question);
  }
  console.log("WASM/native reports identical:", requests.length);
}

let count = 0;
for (const line of read("data/quran/quran-uthmani.txt").toString().split(/\r?\n/)) {
  if (!/^\d+\|/.test(line)) continue;
  const [s, a, arabic] = line.split("|");
  const key = s + ":" + a;
  const { evidence } = ask_question(key);
  assert.equal(evidence.length, 1, key);
  assert.equal(evidence[0].arabic, arabic, key);
  assert.deepEqual(evidence[0].locator, { quran: [Number(s), Number(a)] }, key);
  const ref = "Quran " + key + " ";
  const report = verify_text(ref + arabic);
  assert.equal(report.verdict, "verified", key);
  assert.ok(report.diagnostics.some((d) => d.code === "QUR-EXACT" && d.reference?.startsWith(ref)), key);
  count++;
}
assert.equal(count, 6236);
console.log("WASM passed", cases, "benchmark cases,", examples.length, "topics and", count, "cited verses.");
