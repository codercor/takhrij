# Takhrij v2.0.0 — Reproducible Benchmarks & Verification Scope

All measurements below were recorded on `takhrij v2.0.0` (release binary, Apple Silicon macOS arm64) using the reproducible scripts committed in this repository.

## 1. Automated Corpus & Regression Verification (`cargo test --workspace`)

| Suite | Scope | Result |
|---|---|---|
| **Exhaustive Quran Round-Trip** | All 6,236 Tanzil Uthmani verses (incl. 112 Basmala-prefixed openings & 29 single-word verses) fed through `verify()` | **6,236 / 6,236 (100.0%)** |
| **Multilingual Named-Surah Sweep** | `Surah <Name> S:1` (EN) + `<Name> suresi S:1` (TR) across all 114 surahs | **228 / 228 (100.0%)** |
| **Advisory Self-Consistency** | Every `authentic_alternative_en` & `authentic_alternative_tr` across all 75 TOML advisories | **150 / 150 (0 self-flags)** |
| **Determinism Stress Check** | 20 repeated calls on ambiguous verses (`1:1`, `55:13`) & multi-collection hadiths (`Bukhari #1` / `Muslim` / `Nawawi #1`) | **100% identical verdict, code & reference** |
| **Lossless Hadith Preservation** | Bukhari #896/#897 literal tab round-trip; Nawawi #2 untruncated full matn; Muslim `2699` -> `2699.01` + `2699.02` & `seq:6853`; `715.10` exact string | **PASS** |
| **CLI / SARIF 2.1.0 / MCP Conformance** | Option A positional file guard, SARIF `unicodeCodePoints` + RFC 3986 URIs + `driver.rules`, MCP `2025-11-25` negotiation, `-32600`/`-32602`, checked `u16`/`u32` bounds | **PASS (26/26 tests)** |

## 2. Standard & Adversarial Benchmarks (`python3 bench/run_bench.py --all`)

Measured via steady-state MCP `2025-11-25` stdio session (after `initialize` + `notifications/initialized` + warm-up):

### A. CrossLingual-Takhrij-Bench (`bench/dataset.jsonl` — 150 cases)

| Metric | Measured Result |
|---|---|
| Overall Verdict + Code + Ref Accuracy | **150 / 150 (100.0%)** |
| Benign False-Accusation Rate | **0.00%** |
| False-Verification Rate | **0.00%** |
| Reference Check Accuracy | **100.0%** |
| Steady-State Latency (p50 / p95 / p99) | **0.43 ms** (`431.5 µs`) / **15.75 ms** / **86.90 ms** |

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
| Steady-State Latency (p50 / p95 / max) | **1.08 ms** / **8.20 ms** / **25.62 ms** |

Covers corrupted hadiths (`HAD-CORRUPT`), omitted negations (`CONTEXT-OMITTED` on Bukhari #13 & Quran 4:43 while allowing relative `ما` in 36:52), mutated prophetic duas (`DUA-CORRUPT`), pure narrator-chain rejection (`حدثنا عبد الله بن يوسف`), conservative harakat checks (`أنعمتُ` vs `3:40`/`3:47` counterexamples), Allah ligature `U+FDF2`, 7-verse Al-Fatiha, 7-word verse splicing, hard negatives (`80:443`, `blood pressure 120:80`, `Opening 9 files`, `Psalm 119:105`, `src/lib.rs:123:45`, `At 1:30 make sure`, `What is Ayatul Kursi?`, `كيف كان يومك`), Arabic-Indic digits, all 7 advisory refutation/rebuttal polarity cases, and all 6 coverage-aware verdict cases (`Verified` vs `PartiallyVerified` vs `Flagged`).

## 3. Measured Artifact Sizes & Browser WASM Telemetry

| Artifact | Measured Size | Runtime Telemetry |
|---|---|---|
| Native CLI + MCP binary (`takhrij`, macOS arm64 LTO) | **5.1 MB** | Embeds 6,236 Quran verses + 14,982 lossless hadiths + 60 duas + 75 advisories |
| WebAssembly bundle (`takhrij_wasm_bg.wasm`) | **4.0 MB** | Edge headless init: **16–38 ms**; JS heap: **2.2–2.4 MB**; 3.2 KB (120-line) mixed doc: **46.4 ms** |
| Standalone `takhrij-core` crate tarball | **3.5 MiB** compressed | Includes `LICENSE`, `DATA_LICENSES.md`, and all verified assets |
| Chrome/Edge Manifest V3 Extension | Unpacked + root-level ZIP | Verified live via Edge `--load-extension`, `0` runtime errors |

## 4. Reproducing Locally & Comparing Against LLMs

```bash
cargo build --release -p takhrij-cli
python3 bench/run_bench.py --all

# Optional: compare any OpenAI-compatible model (BYO API key) on the same JSONL
OPENAI_API_KEY=... python3 bench/run_bench.py --dataset bench/adversarial.jsonl --llm-model gpt-4o-mini
```

## 5. Known Limitations & Explicit Scope

- **Not a held-out scholarly benchmark:** Both JSONL suites are curated regression and evaluation sets constructed during engineering and adversarial review; passing them proves contract adherence on tested classes, not universal coverage over all Arabic literature.
- **Embedded hadith full-text coverage:** Full Arabic matn matching currently covers **Sahih al-Bukhari** (7,580 records), **Sahih Muslim** (7,360 records), and **Forty Hadith of al-Nawawi** (42 records). Citations to the remaining 9 collections (*Sunan Abi Dawud*, *Jami' at-Tirmidhi*, *Sunan an-Nasa'i*, *Sunan Ibn Majah*, *Muwatta Malik*, *Musnad Ahmad*, *Riyad as-Salihin*, *Hisn al-Muslim*, *Al-Adab al-Mufrad*) are checked for numbering bounds only, not full-text matn matching.
- **Advisory catalog bounds:** Claims outside the 75 TOML advisories in `data/advisories/` are not flagged unless they contain corrupted Quran/hadith Arabic or invalid citations.
- **Phonetic alignment:** Latin transliteration matching (`TR`/`EN`/`ID`) is heuristic and returns `suggested_match` (`PHONETIC-MATCH`), never verbatim Arabic verification.
- **Textual provenance only:** `takhrij` checks wording and citations against embedded reference texts; it does not evaluate isnad chains or issue religious rulings (fatwa).
