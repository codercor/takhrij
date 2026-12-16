// Exercise the actual browser binary offline. Run after wasm-pack builds web/pkg.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { reviewCitations } from "../web/citation-review.mjs";
import init, {
  lookup_quran, lookup_hadith_all,
  ask_question,
  ask_followup,
  list_questions,
  verify_answer,
  verify_text,
  ask_v2,
  verify_answer_v2,
  verify_answer_v2_json,
  v2_bundle_info,
} from "../web/pkg/takhrij_wasm.js";

const read = (path) => readFileSync(new URL("../" + path, import.meta.url));
await init({ module_or_path: read("web/pkg/takhrij_wasm_bg.wasm") });

const inspect = text => reviewCitations(text, verify_text(text), { lookup_quran, lookup_hadith_all });
const omitted = inspect('Quran 2:256 "There is compulsion in religion. The right direction is henceforth distinct from error."');
assert.equal(omitted.verdict, 'flagged');
assert.equal(omitted.diagnostics[0].code, 'QUR-NEGATION-OMITTED');
assert.match(omitted.diagnostics[0].comparison, /There is no compulsion/);
assert.equal(inspect('Quran 2:256 There is no compulsion in religion.').error_count, 0);
assert.equal(inspect('Quran 2:256 لا إكراه في الدين').verdict, 'verified');
for (const text of ['Sahih al-Bukhari 3000: Actions are judged by intentions.', 'Actions depend on intentions (Bukhari #3000).']) {
  const result = inspect(text);
  assert.equal(result.verdict, 'caution');
  assert.equal(result.diagnostics[0].code, 'CITATION-UNVERIFIED');
  assert.equal(result.diagnostics[0].comparison, lookup_hadith_all('bukhari', '3000', 'default').records[0].text_ar);
}
const mismatch = inspect('Sahih al-Bukhari 3000: إنما الأعمال بالنيات وإنما لكل امرئ ما نوى');
assert.equal(mismatch.diagnostics[0].code, 'HAD-REF-MISMATCH');
assert.equal(mismatch.diagnostics[1].code, 'HAD-VERIFIED');
assert.equal(inspect('See the schedule at 2:56 tomorrow').diagnostics.length, 0);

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

  // V2 CLI / MCP / WASM parity across TR, EN, AR references, exact-quote search,
  // cross-locale output, live review counts, tamper codes, byte limits, and malformed JS objects.
  const bundleInfo = v2_bundle_info();
  assert.equal(bundleInfo.bundle_kind, "production");
  // Derive expected live active_claim_counts dynamically from the production manifest & review ledger (P1-4)
  const prodManifest = JSON.parse(read("crates/takhrij-core/assets/questions/manifest.json").toString());
  const prodReviews = JSON.parse(read("data/questions/reviews/status.json").toString());
  assert.ok(
    prodReviews.records.every((r) => !r.synthetic_dev_fixture),
    "production review ledger must never contain synthetic dev records"
  );
  for (const loc of ["tr", "en", "ar"]) {
    assert.equal(
      bundleInfo.active_claim_counts[loc],
      prodManifest.active_claim_counts[loc],
      `active_claim_counts mismatch for ${loc}`
    );
  }

  const v2Reqs = [
    { schema_version: 2, question: "Bakara 2:183", input_locale: "tr", output_locale: "tr", previous_topic: null },
    { schema_version: 2, question: "Al-Baqarah 2:183", input_locale: "en", output_locale: "en", previous_topic: null },
    { schema_version: 2, question: "البقرة ٢:١٨٣", input_locale: "ar", output_locale: "ar", previous_topic: null },
    { schema_version: 2, question: "طه ٢٠:٢٥–٢٨", input_locale: "ar", output_locale: "en", previous_topic: null },
    { schema_version: 2, question: "صحيح مسلم ٢٦٩٩.٠١", input_locale: "ar", output_locale: "tr", previous_topic: null },
    { schema_version: 2, question: "Müslim 2699", input_locale: "tr", output_locale: "tr", previous_topic: null },
    { schema_version: 2, question: "في أي آية ورد «لَآ إِكْرَاهَ فِى ٱلدِّينِ»؟", input_locale: "ar", output_locale: "ar", previous_topic: null },
    { schema_version: 2, question: "Which verse contains “There is no compulsion in religion”?", input_locale: "en", output_locale: "tr", previous_topic: null },
    { schema_version: 2, question: "Gıybet haram mı?", input_locale: "tr", output_locale: "en", previous_topic: null },
    { schema_version: 2, question: "Benim hastalığımla yarın oruç tutmam gerekir mi?", input_locale: "tr", output_locale: "tr", previous_topic: null },
  ];

  const v2Calls = [
    { id: 0, method: "initialize", params: { protocolVersion: "2025-11-25", capabilities: {}, clientInfo: { name: "v2-parity", version: "1" } } },
    { method: "notifications/initialized" },
    ...v2Reqs.map((r, i) => ({ id: i + 1, method: "tools/call", params: { name: "takhrij_ask_v2", arguments: r } })),
  ];
  const v2Mcp = spawnSync(process.argv[2], ["mcp"], {
    input: v2Calls.map((c) => JSON.stringify({ jsonrpc: "2.0", ...c })).join("\n") + "\n",
    encoding: "utf8",
    maxBuffer: 16 * 1024 * 1024,
  });
  assert.equal(v2Mcp.status, 0, v2Mcp.stderr);
  const v2McpOut = v2Mcp.stdout.trim().split(/\r?\n/).map((l) => JSON.parse(l)).slice(1);
  assert.equal(v2McpOut.length, v2Reqs.length);

  for (const [i, reqObj] of v2Reqs.entries()) {
    const wasmRep = ask_v2(reqObj);
    const mcpRep = JSON.parse(v2McpOut[i].result.content[0].text);
    const cliOut = spawnSync(process.argv[2], ["ask-v2", "--request", "-"], {
      input: JSON.stringify(reqObj),
      encoding: "utf8",
    });
    assert.equal(cliOut.status, 0, cliOut.stderr);
    const cliRep = JSON.parse(cliOut.stdout);

    assert.deepEqual(wasmRep, mcpRep, `WASM/MCP V2 mismatch on ${reqObj.question}`);
    assert.deepEqual(wasmRep, cliRep, `WASM/CLI V2 mismatch on ${reqObj.question}`);

    const verObj = verify_answer_v2(reqObj, wasmRep);
    const verJson = verify_answer_v2_json(JSON.stringify(reqObj), JSON.stringify(wasmRep));
    assert.deepEqual(verObj, verJson);
    if (wasmRep.status === "answered") {
      assert.deepEqual(verObj, { verified: true, code: "ok" });
    } else {
      assert.deepEqual(verObj, { verified: false, code: "not_answered" });
    }
  }

  // Tamper tests & malformed JS / duplicate JSON key rejection on WASM V2
  const refReq = v2Reqs[0];
  const refRep = ask_v2(refReq);
  assert.deepEqual(verify_answer_v2({ ...refReq, output_locale: "en" }, refRep), { verified: false, code: "request_mismatch" });
  assert.deepEqual(verify_answer_v2(refReq, { ...refRep, rules_version: "9.9.9" }), { verified: false, code: "rules_mismatch" });
  assert.deepEqual(verify_answer_v2(refReq, { ...refRep, bundle_sha256: "0".repeat(64) }), { verified: false, code: "bundle_mismatch" });
  assert.deepEqual(verify_answer_v2(refReq, { ...refRep, answer: refRep.answer + "!" }), { verified: false, code: "report_mismatch" });
  const badEv = structuredClone(refRep);
  badEv.evidence[0].arabic = "tampered";
  assert.deepEqual(verify_answer_v2(refReq, badEv), { verified: false, code: "evidence_mismatch" });

  // Raw duplicate JSON key & oversized payloads rejected BEFORE JSON.parse (`P1-3`)!
  const dupReqJson = '{"schema_version":2,"question":"Bakara 2:183","question":"Bakara 2:255","input_locale":"tr","output_locale":"tr","previous_topic":null}';
  assert.throws(() => verify_answer_v2_json(dupReqJson, JSON.stringify(refRep)));
  assert.throws(() => verify_answer_v2_json(JSON.stringify(refReq).padEnd(256 * 1024 + 1), JSON.stringify(refRep)));
  assert.throws(() => verify_answer_v2_json(JSON.stringify(refReq), JSON.stringify(refRep).padEnd(8 * 1024 * 1024 + 1)));

  // Accessor getter (with 0 invocations!), custom toJSON, sparse array, NaN, cycle, and unpaired UTF-16 surrogates rejected by wire_value!
  const withGetter = structuredClone(refRep);
  let getterReads = 0;
  Object.defineProperty(withGetter, "answer", { enumerable: true, get: () => { getterReads++; return refRep.answer; } });
  assert.throws(() => verify_answer_v2(refReq, withGetter));
  assert.equal(getterReads, 0, "rejected getter must never be invoked");
  assert.throws(() => verify_answer_v2(refReq, { ...refRep, toJSON: () => refRep }));
  assert.throws(() => verify_answer_v2(refReq, { ...refRep, schema_version: NaN }));
  const cyclic = structuredClone(refRep);
  cyclic.suggestions = cyclic;
  assert.throws(() => verify_answer_v2(refReq, cyclic));
  const sparse = structuredClone(refRep);
  delete sparse.evidence[0];
  assert.throws(() => verify_answer_v2(refReq, sparse));
  assert.throws(() => ask_v2({ ...refReq, question: "Bakara 2:183" + String.fromCharCode(0xd800) }));
  assert.throws(() => ask_v2({ ...refReq, question: "Bakara 2:183" + String.fromCharCode(0xdc00) }));
  assert.throws(() => ask_v2({ ...refReq, [String.fromCharCode(0xd800)]: 1 }));
  assert.throws(() => verify_answer_v2_json(JSON.stringify(refReq).replace("2:183", "2:183" + String.fromCharCode(0xd800)), JSON.stringify(refRep)));
  console.log("WASM/CLI/MCP V2 parity & tamper checks identical:", v2Reqs.length);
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
