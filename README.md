# takhrij (تخريج)

**A cross-lingual, deterministic Rust verification firewall for Quranic verses, 14,956 Sahih hadiths, Ma'thur duas, Hadith citations, and the Open Mawdu'at Advisory Database.**

*`clippy` + `osv-scanner` for sacred texts, AI outputs, and viral religious forwards — 3.5 MB single-binary CLI, SARIF 2.1.0 CI linter, 6-tool stdio MCP server, Manifest V3 Chrome extension, and 2.4 MB offline WebAssembly engine.*

**Read in:** **English** · [Türkçe](README.tr.md) · [العربية](README.ar.md) · **[Live Offline Web Demo](https://codercor.github.io/takhrij/)**

[![CI](https://github.com/codercor/takhrij/actions/workflows/ci.yml/badge.svg)](https://github.com/codercor/takhrij/actions/workflows/ci.yml)
[![Pages](https://github.com/codercor/takhrij/actions/workflows/pages.yml/badge.svg)](https://codercor.github.io/takhrij/)
[![Crates.io](https://img.shields.io/crates/v/takhrij-cli.svg)](https://crates.io/crates/takhrij-cli)
[![Rust](https://img.shields.io/badge/Rust-1.85%2B-orange)](#quick-start)
[![WASM](https://img.shields.io/badge/WebAssembly-2.14%20MB%20gzip-2456d6)](https://codercor.github.io/takhrij/)
[![License: MIT](https://img.shields.io/badge/Code%20License-MIT-0f5c45)](LICENSE)
[![Data Provenance](https://img.shields.io/badge/Quran%20Text-Tanzil%20Verbatim-0f5c45)](DATA_LICENSES.md)

<p align="center">
  <a href="https://codercor.github.io/takhrij/">
    <img src="web/share.jpg" alt="takhrij offline Rust and WebAssembly sacred-text verification engine" width="900">
  </a>
</p>

---

## Why `takhrij`?

Every day, two parallel waves of religious misinformation circulate unchecked:
1. **LLM Scripture Hallucinations:** Frontier language models routinely drop or mutate words inside Quranic verses, splice non-consecutive verses together, cite wrong surah/ayah numbers, or invent realistic-sounding Hadith references (`Sahih al-Bukhari 7842` — impossible; canonical max is `7563`).
2. **Viral Fake Duas & Fabricated Hadiths (*Mawdu'at*):** Millions of WhatsApp, Instagram, and X forwards circulate chain-message threats (*"forward to 10 people or..."*), guaranteed numerical rituals (*"recite 41 times..."*), and classically refuted sayings attributed to the Prophet (ﷺ) — often written in messy Turkish, English, or Indonesian Latin transliteration rather than Arabic.

Existing tools either check **only Arabic Quran verses** or wrap another LLM around the problem (which hallucinates too). **`takhrij`** solves this deterministically in pure Rust — **zero model weights, zero network calls, zero hallucination**.

```text
$ takhrij check "According to Sahih al-Bukhari 7842 and Quran Al-Baqarah 295:
الله لا اله الا هو العزيز الحكيم لا تاخذه سنة ولا نوم
Also remember: Seek knowledge even unto China."

error[MWD-FABRICATED]: [MWD-2026-0016] 'Seek Knowledge Even Unto China' (Utlubu al-'Ilm wa law bi'l-Sin)
  --> <input>:3:16
    |
  3 | Also remember: Seek knowledge even unto China.
    |                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  = Classical critics including Ibn Hibban, Ibn al-Jawzi, and al-Dhahabi graded it batil/fabricated.
  help: Cite Sahih Muslim 2699 or Sunan Ibn Majah 224.

error[HAD-FAKE-REF]: Impossible Hadith citation: Sahih al-Bukhari #7842
  --> <input>:1:14
    |
  1 | According to Sahih al-Bukhari 7842 and Quran Al-Baqarah 295:
    |              ^^^^^^^^^^^^^^^^^^^^^
  = Exceeds maximum canonical numbering of Sahih al-Bukhari (7563 hadiths; upper edition bound 7590).

error[QUR-INVALID-REF]: Out-of-bounds Ayah in Al-Baqara (2:295 > 286)
  --> <input>:1:45
    |
  1 | According to Sahih al-Bukhari 7842 and Quran Al-Baqarah 295:
    |                                             ^^^^^^^^^^^^^^^
  = Surah Al-Baqara (البقرة) has only 286 verses.

error[QUR-CORRUPT]: Corrupted Quranic text near Al-Baqara (2:255) — 2 word discrepancy(ies)
  --> <input>:2:1
    |
  2 | الله لا اله الا هو العزيز الحكيم لا تاخذه سنة ولا نوم
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  = diff: الله لا اله الا هو [العزيز]->[الحي] [الحكيم]->[القيوم] لا تاخذه سنه ولا نوم

FLAGGED: 4 error(s), 0 warning(s), 0 verified
```

---

## Key Engineering Differentiators

| Capability | How `takhrij` Implements It |
|---|---|
| **Uthmani ↔ Imlai Orthography Engine** | Zero-copy Arabic normalizer preserving exact UTF-8 byte offsets; expands Uthmani dagger-alef (`U+0670`) & `ءا`/`ـٔ` forms to match modern keyboard Arabic while keeping Tanzil source text 100% verbatim. |
| **Offline Sahih Hadith Verification (14,956 Matns)** | Stop-word-filtered inverted index over public-domain classical Arabic texts of *Sahih al-Bukhari* (`7,554`), *Sahih Muslim* (`7,360`), and *Forty Hadith of al-Nawawi* (`42`) in just `986.5 KB` compressed (`HAD-VERIFIED` + `lookup bukhari:6306`). |
| **Cross-Lingual Phonetic Aligner** | Maps **Arabic script** AND **messy Turkish/English/Indonesian Latin transliterations** (e.g. `"Kul huvallahu ehad"`, `"Hasbinallah ve nimel vekil"`, `"Rabbena atina fiddünya..."`) into the **same ASCII consonantal skeleton** with solar-assimilation handling and weighted edit distance — zero ML weights. |
| **Multi-Verse, Corruption & Splice Detection** | Verifies single verses, partial excerpts, and consecutive 2–4 ayah recitations across all **6,236 Quran verses**; reports **word-level Arabic diffs** (`QUR-CORRUPT`), catches non-consecutive **spliced verses** (`QUR-SPLICED`), and cross-checks adjacent citations (`QUR-REF-MISMATCH`). |
| **Open Mawdu'at CVE Advisory DB (75 Entries)** | Inspired by [RustSec](https://rustsec.org/) and [OSV](https://osv.dev/): **75 standalone PR-reviewed TOML advisories** (`data/advisories/MWD-2026-0001.toml` … `0075.toml`), compile-time validated via `build.rs` with mandatory classical/institutional citations and authentic alternatives. |
| **Honest Personal Prayer Respect** | Never gatekeeps personal worship. Unattributed prayers in Turkish/English (*"Allah'ım aileme sağlık ver"*) are classified as `personal_or_unattributed` (`DUA-PERSONAL`) with **0.0% false positives**. |
| **One Rust Core → 5 Targets** | Native `takhrij` CLI (`3.5 MB`), SARIF 2.1.0 CI linter, 6-tool stdio **MCP server**, pure-Rust `takhrij-core` crate, **Manifest V3 Chrome/Edge extension** (`extension/`), and **2.4 MB (2.14 MB gzip) WebAssembly** web app ([live demo](https://codercor.github.io/takhrij/)). |

---

## Benchmark: `CrossLingual-Takhrij-Bench` (150 Cases)

Measured on the `v1.0.0` release native `takhrij` binary (steady-state MCP stdio session over all 150 cases in [`bench/dataset.jsonl`](bench/dataset.jsonl)):

| Category | Score | Accuracy | What It Tests |
|---|---:|---:|---|
| `corrupted_spliced_quran` | 18 / 18 | **100.0%** | Word substitutions, dropped words, multi-verse corruptions, spliced verses, citation mismatches |
| `fabricated_citations` | 16 / 16 | **100.0%** | Impossible Bukhari/Muslim/Tirmidhi/Abu Dawud/Nasa'i/Ibn Majah numbers & out-of-bounds surah/ayah refs |
| `mawdu_and_hoaxes` | 50 / 50 | **100.0%** | Viral TR/EN/AR fabricated duas, WhatsApp chain hoaxes, classic *Mawdu'at*, weak-wording traps |
| `transliterated_authentic` | 24 / 24 | **100.0%** | Messy Turkish & English Latin transliterations (including short verses) aligned phonetically to Arabic |
| `authentic_arabic` | 14 / 14 | **100.0%** | Verbatim Uthmani & Imlai Quran verses, consecutive multi-verse quotes, authentic prophetic duas |
| `sahih_arabic_hadith` | 12 / 12 | **100.0%** | Classical Arabic *Sahih al-Bukhari*, *Sahih Muslim*, and *Nawawi 40* matns verified offline |
| `benign_personal_prayers` | 16 / 16 | **100.0%** | Personal TR/EN prayers & everyday timestamps — **0.0% false positives** |
| **Overall** | **150 / 150** | **100.0%** | **p50 latency: 2.16 ms** · **p95: 17.95 ms** · Zero network · Zero GPU |

Reproduce locally or benchmark any OpenAI-compatible frontier LLM side-by-side on the exact same 150 cases:

```bash
cargo build --release -p takhrij-cli
python3 bench/run_bench.py

# Optional: compare any LLM (BYO API key)
OPENAI_API_KEY=... python3 bench/run_bench.py --llm-model gpt-5
```

See [`bench/RESULTS.md`](bench/RESULTS.md) for full methodology and latency percentiles.

---

## Quick Start

### 1. CLI Linter, Lookup & SARIF 2.1.0 CI

```bash
# Install directly from crates.io (or download a prebuilt binary from Releases)
cargo install takhrij-cli

# Or build from source
cargo build --release -p takhrij-cli

# Verify any text (English or Turkish diagnostics: --lang tr)
takhrij check --lang tr "Ramazan'ın başladığını ilk müjdeleyene cehennem ateşi haramdır"

# Verify a messy Turkish Latin transliteration via phonetic alignment
takhrij check "Kul huvallahu ehad"
takhrij check "Rabbena atina fiddünya haseneten ve fil ahireti haseneten ve kina azabennar"

# CI / GitHub Code Scanning SARIF 2.1.0 mode (exits 1 if Flagged)
takhrij check --sarif --fail-on-error llm_output.md > takhrij.sarif

# Look up any verbatim Tanzil Quran verse OR Sahih Hadith Arabic matn offline
takhrij lookup 67:16
takhrij lookup bukhari:6306
takhrij lookup muslim:1

# Search 60 canonical Ma'thur duas
takhrij dua anxiety

# Browse or validate all 75 Open Mawdu'at advisories
takhrij advisory list
takhrij advisory show MWD-2026-0006
takhrij advisory validate data/advisories
```

### 2. Model Context Protocol (MCP) Server

Plug `takhrij` directly into **Claude Desktop, Cursor, Antigravity, Codex, or OpenCode** as a deterministic anti-hallucination guardrail:

```json
{
  "mcpServers": {
    "takhrij": {
      "command": "/path/to/takhrij/target/release/takhrij",
      "args": ["mcp"]
    }
  }
}
```

Exposed MCP tools (6):
- `takhrij_verify` — full document/LLM response verification & linting
- `takhrij_lookup_quran` — verbatim Tanzil Uthmani verse + Pickthall/Elmalılı translations
- `takhrij_lookup_hadith` — offline lookup of classical Arabic *Bukhari*, *Muslim*, or *Nawawi 40* matns
- `takhrij_search_dua` — search 60 canonical *Ma'thur* duas by topic or transliteration
- `takhrij_get_advisory` — retrieve full scholarly record for any `MWD-YYYY-NNNN` ID
- `takhrij_stats` — embedded corpus and advisory DB telemetry

### 3. Rust Library (`takhrij-core`)

```rust
use takhrij_core::TakhrijEngine;

fn main() {
    let engine = TakhrijEngine::global();
    let report = engine.verify("Hasbinallah ve nimel vekil");
    println!("verdict={:?} diagnostics={}", report.verdict, report.diagnostics.len());
}
```

### 4. Offline WASM Web Demo & Chrome/Edge Extension

Try it live with zero server calls at **[codercor.github.io/takhrij](https://codercor.github.io/takhrij/)**, or build locally:

```bash
wasm-pack build crates/takhrij-wasm --release --target web --out-dir ../../web/pkg
python3 -m http.server 8080 --directory web
```

To install the offline **Manifest V3 Chrome/Edge/Brave Extension** (`extension/`):
1. Download `takhrij-extension-v1.0.0.zip` from [GitHub Releases](https://github.com/codercor/takhrij/releases/tag/v1.0.0) (or copy `web/pkg` into `extension/pkg`).
2. Open `chrome://extensions`, enable **Developer mode**, click **Load unpacked**, and select the `extension/` folder.
3. Highlight any text on WhatsApp Web, X, or ChatGPT → right-click → **Verify selected text with takhrij**.

---

## Workspace Architecture

```text
takhrij/
├── crates/
│   ├── takhrij-core/     # Pure Rust engine + build.rs advisory validator + embedded zlib corpora
│   ├── takhrij-cli/      # `takhrij` CLI (clippy ANSI, JSON, SARIF 2.1.0, 6-tool stdio MCP server)
│   └── takhrij-wasm/     # wasm-bindgen bindings for offline browser & extension execution
├── data/
│   ├── quran/            # Verbatim Tanzil Uthmani (6,236 verses), Pickthall, Elmalılı, 114-surah metadata
│   ├── mathur/           # 60 canonical Quranic + Sahih/Hasan prophetic duas (core_duas.toml)
│   ├── citations/        # Canonical Hadith collection numbering bounds (12 collections)
│   └── advisories/       # 75 standalone CVE-style Open Mawdu'at advisories (MWD-2026-0001..0075.toml)
├── extension/            # Offline Manifest V3 Chrome/Edge/Brave browser extension
├── web/                  # Offline WebAssembly web app deployed to GitHub Pages
├── bench/                # 150-case CrossLingual-Takhrij-Bench dataset & reproducible runner
└── scripts/              # Verbatim Tanzil SHA-256 verification & asset packers
```

---

## Scholarly Integrity & Licensing

- **Non-Sectarian Scope:** `takhrij` strictly verifies **textual integrity, bibliographic citation bounds, and consensus *takhrij* provenance** — never taking sides in legitimate *fiqh* (*madhhab*) or theological disputes.
- **License Hygiene:** Source code is **MIT Licensed** ([`LICENSE`](LICENSE)). Scriptural texts, classical Arabic hadith matns, and scholarly metadata follow strict separation and attribution documented in [`DATA_LICENSES.md`](DATA_LICENSES.md).
- **Tanzil Attribution:** The Arabic Quranic text is distributed verbatim from the [Tanzil Project](https://tanzil.net/) (CC BY 3.0, unmodified).
- **Contribute an Advisory:** See [`CONTRIBUTING.md`](CONTRIBUTING.md) to submit a new `MWD-YYYY-NNNN.toml` advisory via Pull Request.
