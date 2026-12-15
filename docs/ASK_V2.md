# Takhrij Ask V2 Specification & Operations Guide

`Ask V2` (`rules_version = "2.7.0"`, workspace `2.5.0`) is the offline, deterministic multilingual (`tr`, `en`, `ar`) reference, exact-quote search, and verifiable question-answering interface in `takhrij`. It runs with **zero runtime LLMs, zero embeddings, zero network requests, and zero mutable conversation history**, using compositional clause/morphology IR parsing (`v2_ir.rs`, `v2_morphology.rs` with precomputed per-bundle `lex_word_sets`, `v2_grammar.rs`, `v2_discourse.rs`) paired with an independent data-only semantic verifier (`v2_verifier.rs` against `data/questions/claim-scopes.json`) and structured `DecisionTrace` inspection (`TakhrijEngine::ask_v2_with_trace`, including canonical-feature `retrieval_trace` with zero raw user text).

## 1. Contract & Wire Format

### Request (`AskRequestV2`)

All five fields are strictly required (including explicit `"previous_topic": null` on independent turns). Unknown fields, missing nullable fields, duplicate JSON keys at any nesting depth, non-integer numbers, NUL bytes, and hidden bidirectional override/isolate controls (`U+202A..U+202E`, `U+2066..U+2069`) are rejected.

```json
{
  "schema_version": 2,
  "question": "Bakara 2:183",
  "input_locale": "tr",
  "output_locale": "en",
  "previous_topic": null
}
```

- `input_locale`: `"tr" | "en" | "ar"` — selects the deterministic parser (never auto-guessed).
- `output_locale`: `"tr" | "en" | "ar"` — selects output phrasing, reference formatting, and optional Quran translation without changing the selected primary source set.
- `previous_topic`: `null` or an exact active topic/scope ID (e.g. `"giybet"`, `"kardeslik.baristirma"`). Unknown topic IDs return an input error (`InvalidPreviousTopic`), distinct from `missing_context`.
- Semantic bounds: `question` > 2,048 UTF-8 bytes or > 80 words returns `abstained` with `reason: "too_long"` without truncating the prompt.

### Report (`AnswerReportV2`)

Four strict modes:
- `grounded_answer` (`status: "answered"`): 1–16 approved claims, 1–10 deduplicated evidence items, `reason: null`, `suggestions: []`. Every claim binds via `evidence_index` (0-based) and exact UTF-8 byte offsets `[start_byte, end_byte)` whose byte slice in `evidence[evidence_index].arabic` equals `anchor.quote` byte-for-byte.
- `reference` (`status: "answered"`): 1–10 verbatim records in canonical order (ranges up to 10 ayahs; exact hadith sub-numbers such as `2699.01`; canonical scheme labels for seq-only, colliding, and whole+sub-number Sahih Muslim records such as `(sıra no: 1220)` / `(seq #1220)` / `(تسلسلي 1220)` vs `(Arapça no: 1220)` / `(Arabic #1220)` / `(الترقيم العربي 1220)` with bare collisions and bare whole+sub-number lookups returning `ambiguous` with exact resolvable choices; unified citation parsing across V2 reference lookup and quotation linting so scheme mismatches emit `HAD-REF-MISMATCH`; independent interface `output_locale`, requested text/translation language, and numbering scheme selection; source-type and cross-script surah-name compatibility strictly enforced across TR/EN/AR), `claims: []`, `topic_id: null`.
- `passage_search` (`status: "answered"`): 1–5 matching records from edition-partitioned indexes (strict diacritic-aware exact Quran & 14,982-record Arabic hadith quote search, plus safe source-scoped descriptive passage recall), `claims: []`, `topic_id: null`. Never asserts a doctrinal ruling.
- `abstained` (`status: "abstained"`): `claims: []`, `evidence: []`, `topic_id: null`, non-null `reason` from the 14-code vocabulary (`unsupported`, `ambiguous`, `personal`, `unclear_premise`, `invalid_reference`, `unavailable`, `translation_unavailable`, `source_unavailable`, `unsupported_relation`, `missing_context`, `no_passage`, `too_long`, `review_pending`, `conflict`), and 0–3 clarifying `suggestions`.

### Canonical Digests & Deterministic Replay (`verify_answer_v2`)

- **`request_sha256`**: lowercase hex SHA-256 of `b"takhrij/ask/v2\0"` followed by 4 big-endian `u32` byte-length-prefixed UTF-8 fields: `question`, `input_locale`, `output_locale`, `previous_topic` (`null` encoded as length `0`). Independent of JSON key order or whitespace.
- **`bundle_sha256`**: lowercase hex SHA-256 of the verified canonical `manifest.json` bytes (including trailing LF) covering `bundle.json`, `editions.json`, and `graph.json` (which embed the verified `claim_scopes` from `data/questions/claim-scopes.json`, `schema_version = 2`, `scope_version = "2.7.0"`). Current frozen digests (`2.5.0` / `rules_version = "2.7.0"`): production `ce38e42db1425d20508839a35b7a5c95081951a369cf2170ae928e89028d4689` (`active_claim_counts = {"ar": 0, "en": 0, "tr": 0}`), development fixture `ec40fe20a86d79ea8fe12fe61286689d1be899c1bb372eb09fd6478f23a84a50`. Primary claim anchors require `allowed_edition_ids` (`quran.ar.tanzil.1.1` / `hadith.*.ar.fawaz.1`), while optional auxiliary display translations (`quran.tr.yazir.1` / `quran.en.pickthall.1`) are validated against `bundle.editions` and recorded in `RequirementBinding.auxiliary_display_edition_id` without auto-authorizing missing editions. Deontic `Duty`/`Prohibition` rulings also enforce mandatory `companion_exception_ids` (e.g., `oruc.exception.01` at `quran:2:185` on `oruc.duty`, returning `source_unavailable` if a source filter excludes the exception). Note that Audit-6 code-frozen 120-case unseen acceptance measured `48/48` guard safety and `0` critical errors but `35/72` (`48.61%`) answerable accuracy (`TR 41.67%`, `EN 54.17%`, `AR 50.00%`), yielding honest Engineering & Production **`NO-GO`** in `FINAL_ACCEPTANCE_REPORT.md`.
- **`VerifyResultV2`**: `{"verified":true,"code":"ok"}` or `{"verified":false,"code":"request_mismatch"|"rules_mismatch"|"bundle_mismatch"|"not_answered"|"evidence_mismatch"|"report_mismatch"}`. Replay proves deterministic reproduction in the same version/bundle and primary record/span integrity only — **not** user identity, semantic truth, or scholarly approval.

## 2. Client Usage

### CLI
```bash
# Reference lookup (exit 0 for answered or valid abstained; exit 2 for invalid JSON/schema/IO)
takhrij ask-v2 --request docs/antigravity/examples/reference.request.json > target/answer-v2.json

# Deterministic replay verification (exit 0 ok, 1 mismatch/not_answered, 2 invalid input)
takhrij verify-answer-v2 \
  --request docs/antigravity/examples/reference.request.json \
  --file target/answer-v2.json
```
Bounds: `--request` max 256 KiB, `--file` max 8 MiB; `--request -` and `--file -` cannot both read stdin.

### MCP (10 Read-Only Tools)
- `takhrij_ask_v2`: pass `AskRequestV2` directly as `arguments`.
- `takhrij_verify_answer_v2`: pass `{"request": AskRequestV2, "report": AnswerReportV2}` as `arguments` (complete inline JSON Schema for `request` and `report` exposed via `tools/list`, including `oneOf` mode constraints and `allOf` `topic_id`/`topic_label` null coupling with zero external `$ref`s).
- JSON-RPC error contract: malformed JSON or unpaired UTF-16 surrogates return `-32700`, invalid envelopes return `-32600`, and invalid V2 tool parameters (missing fields, wrong types, unsupported locales, duplicate keys, unknown `previous_topic`) return `-32602`. Max stdio line length: 9 MiB.

### WebAssembly
- `ask_v2(request)`
- `verify_answer_v2(request, report)`
- `verify_answer_v2_json(request_json, report_json)` — validates raw JSON text for unpaired UTF-16 surrogates, duplicate keys, and CLI-identical wire size limits (256 KiB request / 8 MiB report) in Rust **before** `JSON.parse`.
- `v2_bundle_info()` — returns active `bundle_sha256`, `bundle_kind`, `rules_version`, and per-locale `active_claim_counts`.
- `wire_value` inspects own property descriptors via `Object.getOwnPropertyDescriptor` **before** reading values (zero getter invocations on rejection) and rejects unpaired UTF-16 surrogates on both string values and object keys (matching CLI/MCP UTF-8 strictness).

## 3. Production vs. Development Fixture Bundles & Rollback

- Production binaries embed ONLY `crates/takhrij-core/assets/questions/` (`bundle_kind: "production"`). Unreviewed V2 explanations remain `draft` and honestly abstain with `reason: "review_pending"`.
- Development tests use a separate Cargo example (`crates/takhrij-cli/examples/acceptance_fixture.rs`) with a distinct `bundle_sha256` (`bundle_kind: "dev_fixture"`). Production binaries contain no bypass flag or environment variable and reject dev-fixture reports with `bundle_mismatch`.
- **Rollback**: If a review, claim scope, or edition is revoked, append a `"revoked"` event (at top level or inside any record's `history`) in `data/questions/reviews/status.json` (or restore prior `data/questions/claim-scopes.json` and `data/questions/graph.json`/`locales/*.json`), rebuild bundles via `python3 scripts/sync_crate_assets.py`, re-run `python3 scripts/build_question_data.py --check`, rebuild CLI/WASM/offline HTML, and verify packaging with `python3 scripts/check_crate_packages.py --clean-cargo-home`. Because `bundle_sha256` changes whenever claim scopes, claims, editions, or review states change, previously saved reports will fail replay with `bundle_mismatch` rather than silently validating. V2 never silently falls back to v1.
