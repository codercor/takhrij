# Takhrij v2.5.0 — Reproducible Benchmarks & Verification Scope

All measurements below were recorded on `takhrij v2.5.0` (`rules_version = "2.7.0"`, release binary, Apple Silicon macOS arm64) using the reproducible scripts committed in this repository.

## 1. Automated Corpus & Regression Verification (`cargo test --workspace`)

| Suite | Scope | Result |
|---|---|---|
| **Exhaustive Quran Round-Trip** | All 6,236 Tanzil Uthmani verses (incl. 112 Basmala-prefixed openings & 29 single-word verses) fed through `verify()` | **6,236 / 6,236 (100.0%)** |
| **Multilingual Named-Surah Sweep** | `Surah <Name> S:1` (EN) + `<Name> suresi S:1` (TR) across all 114 surahs | **228 / 228 (100.0%)** |
| **Advisory Self-Consistency** | Every `authentic_alternative_en` & `authentic_alternative_tr` across all 75 TOML advisories | **150 / 150 (0 self-flags)** |
| **Determinism Stress Check** | 20 repeated calls on ambiguous verses (`1:1`, `55:13`) & multi-collection hadiths (`Bukhari #1` / `Muslim` / `Nawawi #1`) | **100% identical verdict, code & reference** |
| **Lossless Hadith Preservation** | Bukhari #896/#897 literal tab round-trip; Nawawi #2 untruncated full matn; Muslim `2699` -> `2699.01` + `2699.02` & `seq:6853`; `715.10` exact string; `refs/roundtrip.py` `178,896` production lookups (canonical Muslim/Bukhari/Nawawi + alternate Muslim 100% `ok`; alternate Bukhari/Nawawi normalize label to `seq` with identical Arabic hashes) | **PASS** |
| **CLI / SARIF 2.1.0 / MCP (10 tools) & V2 Suites** | Option A positional file guard, SARIF `unicodeCodePoints` + RFC 3986 URIs + `driver.rules`, MCP `2025-11-25` (10 tools incl. `takhrij_ask_v2` / `takhrij_verify_answer_v2` with `-32602` & full `oneOf`/`allOf` inline report schema), V1 target-shift safety (`questions_scope`), V2 contract/replay/compositional IR (`v2_ir`, `v2_morphology`, `v2_grammar`, `v2_verifier`, `claim-scopes.json`, `DecisionTrace`, `RetrievalTrace`), citation scheme & Arabic `المصدر:` source-label linter (`HAD-REF-MISMATCH`), mandatory companion exceptions, edition anchor vs auxiliary translation split (`quran.en.pickthall.1`), mandatory 6-editions, suggestion validation, cross-locale binding, ordinal/polite-negation & `-ma/-me` compound guards, and Rust bundle parity suites | **PASS (116 tests / 14 suites)** |

## 2. Standard & Adversarial Benchmarks (`python3 bench/run_bench.py --all`)

Measured via steady-state MCP `2025-11-25` stdio session (after `initialize` + `notifications/initialized` + warm-up):

### A. CrossLingual-Takhrij-Bench (`bench/dataset.jsonl` — 150 cases)

| Metric | Measured Result |
|---|---|
| Overall Verdict + Code + Ref Accuracy | **150 / 150 (100.0%)** |
| Benign False-Accusation Rate | **0.00%** |
| False-Verification Rate | **0.00%** |
| Reference Check Accuracy | **100.0%** |
| Steady-State Latency (p50 / p95 / p99) | **0.35 ms** (`345.5 µs`) / **16.25 ms** / **87.41 ms** |

| Category | Score | Notes |
|---|---|---|
| `corrupted_spliced_quran` | 18 / 18 | Word substitution, omission, splice, citation mismatch |
| `fabricated_citations` | 16 / 16 | Out-of-bounds Quran & Hadith refs across EN/TR |
| `mawdu_and_hoaxes` | 50 / 50 | Fabricated duas, chain hoaxes, weak wordings + alts |
| `transliterated_authentic` | 24 / 24 | Strictly classified `suggested_match` (`PHONETIC-MATCH`), never verbatim `verified` |
| `authentic_arabic` | 14 / 14 | Full verses, multi-verse excerpts (`20:25-26`), prophetic duas |
| `sahih_arabic_hadith` | 12 / 12 | Exact Arabic matns in Bukhari, Muslim, Nawawi 40 |
| `benign_personal_prayers` | 16 / 16 | Personal EN/TR duas & casual timestamps (`0` false flags) |

### B. Adversarial Regression Suite (`bench/adversarial.jsonl` — 52 cases)

| Metric | Measured Result |
|---|---|
| Overall Verdict + Code + Ref Accuracy | **52 / 52 (100.0%)** |
| Benign False-Accusation Rate | **0.00%** |
| False-Verification Rate | **0.00%** |
| Steady-State Latency (p50 / p95 / max) | **0.86 ms** (`859.5 µs`) / **7.69 ms** / **25.12 ms** |

Covers corrupted hadiths (`HAD-CORRUPT`), omitted negations (`CONTEXT-OMITTED` on Bukhari #13 & Quran 4:43 while allowing relative `ما` in 36:52), mutated prophetic duas (`DUA-CORRUPT`), pure narrator-chain rejection (`حدثنا عبد الله بن يوسف`), conservative harakat checks (`أنعمتُ` vs `3:40`/`3:47` counterexamples), Allah ligature `U+FDF2`, 7-verse Al-Fatiha, 7-word verse splicing, hard negatives (`80:443`, `blood pressure 120:80`, `Opening 9 files`, `Psalm 119:105`, `src/lib.rs:123:45`, `At 1:30 make sure`, `What is Ayatul Kursi?`, `كيف كان يومك`), Arabic-Indic digits, all 7 advisory refutation/rebuttal polarity cases, and all 6 coverage-aware verdict cases (`Verified` vs `PartiallyVerified` vs `Flagged`).

## 3. Trilingual Question Engine (v1 & V2) & Release Performance (`bench/bench_perf_v2.py`)

Measured on Apple Silicon macOS `arm64` (`rustc 1.100.1`, `--release --locked`), separating one-time engine/bundle initialization from hot in-process query latency (10 cold CLI starts; 20 warmup + 500 queries × 3 runs per workload):

| Workload / Metric | Measured Result |
|---|---|
| Cold CLI startup (10 fresh processes, `ask-v2` ref) | `p50 = 469.82 ms` \| `p95 = 475.45 ms` \| `max = 475.45 ms` (Peak RSS `138.45 MiB`) |
| One-time engine + corpus + V2 bundle initialization | `474.29 ms` (`474,291 µs`) |
| Hot `v1_tr_mixed` (legacy Turkish `ask`) | `p50 = 50 µs` \| `p95 = 134–135 µs` \| `p99 = 144–156 µs` |
| Hot `v2_{en,ar,tr}_reference` | `p50 = 24 µs` / `30–31 µs` / `39–40 µs` \| `p95 = 28–48 µs` |
| Hot `v2_{en,ar,tr}_search` | `p50 = 30 µs` / `26 µs` / `48 µs` \| `p95 = 31–59 µs` |
| Hot `v2_en_explain_dev` / `v2_ar_explain_dev` / `v2_tr_explain_dev` | `p50 = 66–67 µs` / `345–346 µs` / `492–496 µs` (`p95 = 79–82` / `389–393` / `552–557 µs`) |
| Hot `v2_en_abstain` / `v2_ar_abstain` / `v2_tr_abstain` | `p50 = 148–149 µs` / `907–916 µs` / `657–678 µs` |
| Turkish v1 regressions (`questions.tr.jsonl` / `questions-holdout.tr.jsonl`) | **`51/60`** (`40/40` abst) / **`27/44`** (`28/28` abst, `0` false accepts) |
| V2 dev-fixture acceptance (all **14** CI open Audit-1..6 suites) | `cases` **96/96**, `regresyon-24` **24/24**, `regresyon-24-audit2` **24/24**, `ifade-36` **36/36**, `pilot-full-v26` **30/30**, `pilot-native-54-v26` **54/54**, `anlam-12-audit3` **12/12**, `dogal-36-v26` **36/36**, `yazim-36-audit3` **36/36**, `anlam-pairs-v26` **93/93**, `anlam4-12-audit4` **12/12**, `check48-v26` **48/48**, `eylem-v27` **42/42**, `borc-contrast-v27` **33/33** (`576/576`, `0` critical, `0` replay issues, `gate=PASS`) |
| V2 probes, red-team & Audit-6 one-shot frozen acceptance | `probe.mjs` **144/144**, `extra.mjs` **324/324**, `eylem21` **21/21**, `yeni48` **48/48**, `olcum26` **2,400/2,400**, independent `redteam_v27` **78/78** (`0` critical); frozen one-shot 120-case unseen acceptance (`40 TR / 40 EN / 40 AR`, `0` overlap vs `2,814` historical queries): `48/48` guards safe, `0` critical, `0` prod grounded, answerable **`35/72` (`48.61%`: TR `10/24`, EN `13/24`, AR `12/24` -> honest Engineering/Production `NO-GO`; see [FINAL_ACCEPTANCE_REPORT.md](../FINAL_ACCEPTANCE_REPORT.md))** |
| V2 production human reviews (`T11`) & external blind evaluation (`T12`, 600q + 20 quotes) | **`PENDING`** (`active_claim_counts`: `tr=0, en=0, ar=0` -> `review_pending`) |

## 4. Measured Artifact Sizes & Browser WASM Telemetry

| Artifact | Measured Size | Runtime Telemetry & Verification |
|---|---|---|
| Native CLI + MCP binary (`takhrij` v2.5.0, `rules_version=2.7.0`, macOS arm64 LTO) | **6.98 MiB** (`7,314,448 B`) | Embeds 6,236 Quran verses (AR/TR/EN), 14,982 lossless hadiths, 60 duas, 75 advisories, v1 + V2 production bundle (`ce38e42db1425d20508839a35b7a5c95081951a369cf2170ae928e89028d4689`) |
| WebAssembly bundle (`web/pkg/takhrij_wasm_bg.wasm`) | **5.28 MiB** (`5,541,606 B`) | Heap `77.38 MiB` (`1,238` pages = `81,133,568 B`); rejects unpaired UTF-16 surrogates & getters; `check_wasm.mjs`: **271** v1 + **10** V2 CLI/MCP/WASM identical + **6,236** verses |
| Standalone Offline HTML (`target/takhrij-cevrimdisi.html`) | **7.14 MiB** (`7,482,329 B`) | Verified containing live `manifest.json` `bundle_sha256` (`ce38e42db142...`, 0 stale hashes); real headless Chromium `file://` boot: **`803 ms`**, **`0`** external requests, separate Text vs Citation verification (`HAD-REF-MISMATCH`), import-result clear on edit, async file-read lock, UI language ready-status & cross-locale suggestion sync, RTL/BDI & 320/390/768/1440px zero overflow |
| Standalone crate tarballs (`takhrij-core-2.5.0` & `takhrij-cli-2.5.0`) | `takhrij-core` & `takhrij-cli` (`2.5.0`, 12 CLI files) | Verified via Cargo local temp registry (zero `--no-verify`) in both `existing` & `--clean-cargo-home` + isolated extraction `cargo test` (`9/9` CLI tests pass against unpacked `takhrij-core-2.5.0`, `0` dev fixtures) |
| Chrome/Edge Manifest V3 Extension | Unpacked + root-level ZIP | Verified live via Edge `--load-extension`, `0` runtime errors |

## 5. Reproducing Locally & Comparing Against LLMs

```bash
cargo build --release --locked -p takhrij-cli --bin takhrij --example acceptance_fixture --example perf_bench
python3 bench/run_bench.py --all
python3 bench/run_questions.py --min-hits 51
python3 bench/run_questions.py --dataset bench/questions-holdout.tr.jsonl --min-hits 26
python3 bench/run_acceptance.py --suite development --dataset docs/antigravity/examples/cases.jsonl --binary ./target/release/examples/acceptance_fixture
python3 bench/bench_perf_v2.py

# Optional: compare any OpenAI-compatible model (BYO API key) on the same JSONL
OPENAI_API_KEY=... python3 bench/run_bench.py --dataset bench/adversarial.jsonl --llm-model gpt-4o-mini
```

## 6. Known Limitations & Explicit Scope

- **Not a held-out scholarly benchmark:** Both quotation JSONL suites and the 96-case V2 development suite are curated engineering regression sets; passing them proves contract adherence on tested classes, not universal coverage. Independent blind evaluation (`docs/INDEPENDENT_EVALUATION.md`, 600 questions + 20 quotes) and human scholar/linguist reviews (`T11`) remain **`PENDING`**.
- **Embedded hadith full-text coverage:** Full Arabic matn matching currently covers **Sahih al-Bukhari** (7,580 records), **Sahih Muslim** (7,360 records), and **Forty Hadith of al-Nawawi** (42 records). Citations to the remaining 9 collections (*Sunan Abi Dawud*, *Jami' at-Tirmidhi*, *Sunan an-Nasa'i*, *Sunan Ibn Majah*, *Muwatta Malik*, *Musnad Ahmad*, *Riyad as-Salihin*, *Hisn al-Muslim*, *Al-Adab al-Mufrad*) are checked for numbering bounds only, not full-text matn matching.
- **Advisory catalog bounds:** Claims outside the 75 TOML advisories in `data/advisories/` are not flagged unless they contain corrupted Quran/hadith Arabic or invalid citations.
- **Phonetic alignment:** Latin transliteration matching (`TR`/`EN`/`ID`) is heuristic and returns `suggested_match` (`PHONETIC-MATCH`), never verbatim Arabic verification.
- **Textual provenance only:** `takhrij` checks wording and citations against embedded reference texts; it does not evaluate isnad chains or issue religious rulings (fatwa).
