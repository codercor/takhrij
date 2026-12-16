# Changelog

All notable changes to `takhrij` are documented in this file.

## [2.5.0] - 2026-12-15

### Added

- **Developer Integration Recipes ([`examples/`](examples/README.md)):**
  - Added copy-pasteable zero-dependency integration examples for AI agents and applications: [`examples/rust_guardrail.rs`](examples/rust_guardrail.rs) (`takhrij-core = "2.5"`), [`examples/node_wasm_guardrail.mjs`](examples/node_wasm_guardrail.mjs) (WASM ESM guardrail), [`examples/python_guardrail.py`](examples/python_guardrail.py) (CLI `--require-verified` gate + persistent MCP `2025-11-25` stdio client), [`examples/mcp-configs.json`](examples/mcp-configs.json), and [`examples/github-actions-sarif.yml`](examples/github-actions-sarif.yml).
- **Trilingual V2 Verification Contract (`tr`, `en`, `ar`) & Canonical Data Pipeline (`v2.5.0`, `rules_version = 2.7.0`):**
  - Migrated all 98 topics, 76 sub-scopes, 1,009 Turkish aliases, 192 claims, and 152 distinct sources into `data/questions/` (`legacy-map.json`, `graph.json`, `editions.json`, `evidence.json`, `claim-scopes.json`, `locales/{tr,en,ar}.json`, `reviews/status.json`), verified by `scripts/migrate_question_data.py` and `scripts/build_question_data.py --check`.
  - Added pure-Rust FIPS 180-4 SHA-256 (`takhrij-core::sha256`), single-pass strict JSON deserialization (`strict_json.rs`), canonical `request_sha256` / `bundle_sha256` digests, and deterministic replay (`ask-v2`, `verify-answer-v2`).
  - Added trilingual explicit reference resolution (ranges up to 10 ayahs, ordinal & Arabic-Indic digits, script-compatible surah parsing, exact `2699.01` vs ambiguous `2699` Muslim lookup) and edition-partitioned exact-quote + classical Arabic hadith search across 6,236 Quran verses and 14,982 hadiths.
  - Separated production bundles (`crates/takhrij-core/assets/questions/`, unreviewed free-text explanations strictly gated with `review_pending`, `active_claim_counts = 0`) from the isolated `acceptance_fixture` Cargo example used across 14 CI V2 regression suites (`576/576 PASS`).
  - Expanded CLI (`ask-v2`, `verify-answer-v2`), MCP `2025-11-25` stdio server (10 read-only tools including `takhrij_ask_v2` and `takhrij_verify_answer_v2` with inline `oneOf`/`allOf` report schemas), WASM exports (`ask_v2`, `verify_answer_v2`, `verify_answer_v2_json`, `v2_bundle_info`), and the standalone zero-network RTL offline HTML app (`target/takhrij-cevrimdisi.html`).
  - Added `docs/ASK_V2.md`, `docs/REVIEW_GUIDE.md`, `docs/v2/schemas/`, and `docs/v2/examples/`.
- **Legacy Turkish `ask` Guardrails & CLI Verification Gates:**
  - Added `check --require-verified` (exit code 1 for any verdict short of full textual verification), explicit `topic_id` follow-up context, and deterministic v1 `verify-answer` replay.

### Fixed

- **Rust 1.85 MSRV Compatibility (`v2_morphology.rs`):** Replaced a `let_chains` expression so the entire workspace compiles cleanly on Rust 1.85 and `rust:1.85-slim-bookworm` Docker builds.
- **Unified Citation & *Sahih Muslim* Numbering (`corpus.rs`, `citation.rs`, `linter.rs`, `v2_references.rs`):** Unambiguously labeled seq-only, colliding, and whole+sub-numbered Muslim records across V2 lookups and quotation linting, raising `HAD-REF-MISMATCH` on scheme mismatches while separating requested text language from numbering scheme.
- **Compositional IR, Independent Semantic Verifier & Companion Exceptions (`v2_ir.rs`, `v2_grammar.rs`, `v2_discourse.rs`, `v2_morphology.rs`, `v2_verifier.rs`, `v2_retrieval.rs`, `v2_engine.rs`):** Replaced flat token heuristics with a typed multi-reading `QuestionIR` pipeline paired with an independent data-only `ClaimSupportScope` verifier, mandatory companion exceptions on deontic rulings (`oruc.exception.01`), action-target and avoidance-scope guards (`unclear_premise` / `unsupported_relation`), descriptive passage recall disambiguation (`2:280` respite vs `2:282` debt-writing), and strict edition/review ledger separation (`bundle.rs`, `build_question_data.py`).
- **Build-Order, Web UI & Release Gate Hardening (`sync_crate_assets.py`, `build_offline_ask.py`, `check_offline_browser.mjs`, `check_release_gate.py`, `check_crate_packages.py`, `web/ask.js`):** Separated Text vs Citation checks in the browser UI, cleared stale import results on edits, guarded async file reads, enforced live `manifest.json` digests in offline HTML builds, and verified standalone `takhrij-core` / `takhrij-cli` `2.5.0` crates under both existing and clean Cargo caches.
- **Legacy Quote & Turkish Target-Shift Fixes:** Rejected deontic rulings targeting another ruling/prohibition itself (`Faiz yasağı günah mı?`), handled Turkish indefinite pronoun allomorphs (`biri`/`birisi`), resolved cross-check surah names and slash notation, prevented unverified trailing prose from passing full verification, and preserved unresolved hadith citations as `HAD-REF-UNVERIFIED`.

## [1.0.1] - 2026-12-11

### Fixed & Improved
- **Standalone `crates.io` Packaging (`takhrij-core` & `takhrij-cli`):** Bundled pre-validated JSON data snapshots inside `crates/takhrij-core/assets/` with workspace live-TOML validation fallback in `build.rs`, and pinned `takhrij-core = { version = "1.0.1", path = "../takhrij-core" }` in `takhrij-cli`.
- **Automated Cross-Platform Release CI (`.github/workflows/release.yml`):** Automatically builds and attaches `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc` binaries, the Manifest V3 Chrome/Edge extension zip, and `SHA256SUMS.txt` on every `v*` tag.
- **GitHub MIT License Detection & Visual README:** Kept `LICENSE` as pure standard MIT text (data attributions stay in `DATA_LICENSES.md`) and embedded the live product preview (`web/share.jpg`) plus `cargo install takhrij-cli` across `README.md`, `README.tr.md`, and `README.ar.md`.

## [1.0.0] - 2026-12-11

### Added
- **Offline Sahih Hadith Arabic Verification & Lookup (`14,956` classical public-domain matns):**
  - Embedded lossless compressed index (`crates/takhrij-core/assets/sahih_hadith.tsv.zlib`, `986.5 KB`) covering *Sahih al-Bukhari* (`7,554`), *Sahih Muslim* (`7,360`), and *Forty Hadith of al-Nawawi* (`42`) via public-domain classical Arabic texts (`fawazahmed0/hadith-api@1`, The Unlicense).
  - Automatic `HAD-VERIFIED` detection for authentic Arabic hadith excerpts via stop-word-filtered inverted indexing.
  - CLI `takhrij lookup bukhari:6306` / `muslim:1` / `nawawi40:1`, WASM `lookup_hadith`, and MCP `takhrij_lookup_hadith` tool.
- **Expanded Open Mawdu'at CVE Advisory Database (`75` advisories):**
  - Expanded from 50 to **75** standalone PR-reviewed TOML files (`MWD-2026-0001.toml` .. `MWD-2026-0075.toml`) with Turkish, English, and Arabic patterns, classical/institutional citations, and authentic alternatives.
- **Expanded Canonical Ma'thur Dua Directory (`60` entries):**
  - Expanded `data/mathur/core_duas.toml` to 60 Quranic and Prophetic supplications, with Quranic entries auto-hydrated verbatim from Tanzil.
- **Short-Verse Cross-Lingual Phonetic Matching:**
  - High-precision (`>= 0.88`) phonetic matching for short Latin transliterations (`6..=11` skeleton consonants) such as `"Kul huvallahu ehad"` → Al-Ikhlas `112:1`.
- **SARIF 2.1.0 Output for CI & GitHub Code Scanning:**
  - `takhrij check --sarif --fail-on-error <file>` emits spec-compliant SARIF 2.1.0 reports with line/column regions and rule metadata.
- **Offline Manifest V3 Browser Extension (`extension/`):**
  - Chrome / Edge / Brave right-click context menu ("Verify selected text with takhrij") and popup inspector running the compiled Rust WASM engine 100% locally.
- **Redesigned Offline WebAssembly Web App (`web/`):**
  - Rebuilt with `design-taste-frontend` (`tasteskill 2.5`) featuring an EN/TR live WASM inspector, phonetic lab, Quran/Hadith lookup, WhatsApp/X reply copy, pulsing architecture diagram, and searchable 75-advisory registry.
- **Expanded `CrossLingual-Takhrij-Bench` (`150` cases):**
  - 7-category reproducible benchmark achieving **150/150 (100.0%)** accuracy, **0.0%** benign false-positive rate, and **2.16 ms** median latency.
