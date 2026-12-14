# takhrij

**An offline, deterministic Rust linter and reference engine for Quran & hadith quotations, citation errors, and known religious misinformation.**

[![CI](https://github.com/codercor/takhrij/actions/workflows/ci.yml/badge.svg)](https://github.com/codercor/takhrij/actions/workflows/ci.yml)
[![Crates.io](https://img.shields.io/crates/v/takhrij-cli.svg)](https://crates.io/crates/takhrij-cli)
[![docs.rs](https://docs.rs/takhrij-core/badge.svg)](https://docs.rs/takhrij-core)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Live WASM Demo](https://img.shields.io/badge/Live_Demo-Offline_WASM-2456d6)](https://codercor.github.io/takhrij/)
[![MCP 2025-11-25](https://img.shields.io/badge/MCP-2025--11--25_stdio-0f5c45)](#mcp-server-integration)
[![Glama MCP Score](https://glama.ai/mcp/servers/codercor/takhrij/badges/score.svg)](https://glama.ai/mcp/servers/codercor/takhrij)
[![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-codercor-takhrij-b4e9f4fd/badge.svg)](https://www.tensorblock.co/mcp/servers/github-codercor-takhrij-b4e9f4fd)

[English](README.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [**Live Offline Browser Demo**](https://codercor.github.io/takhrij/)

<p align="center">
  <img src="docs/demo.svg" alt="takhrij CLI diagnostic output catching an impossible Bukhari citation, a corrupted Ayat al-Kursi quotation, and an omitted negation" width="860" />
</p>

LLMs routinely corrupt words inside Arabic Quranic verses, splice non-consecutive verses together, cite non-existent hadith numbers (such as `Sahih al-Bukhari 7842`), or repeat viral WhatsApp fabrications. Wrapping a second LLM around scripture checks still hallucinates citations.

`takhrij` checks text locally against an embedded, SHA-256-verified corpus in a single **5.1 MB Rust binary** (or **4.0 MB WebAssembly** bundle). Every diagnostic points to the exact line/column span, word-level diff, and primary source citation, and states its verification limits explicitly.

---

## Install

```bash
# Homebrew (macOS & Linux)
brew install codercor/takhrij/takhrij

# Cargo (Rust 1.85+)
cargo install takhrij-cli

# Prebuilt macOS / Linux binary (SHA-256 verified)
curl -fsSL https://raw.githubusercontent.com/codercor/takhrij/main/install.sh | sh

# Agent Skill (skills.sh) / Claude Code plugin marketplace
npx skills add codercor/takhrij
# or inside Claude Code: /plugin marketplace add codercor/takhrij
```

Prebuilt binaries for Linux (`x86_64`), macOS (`arm64` & `x86_64`), Windows (`x86_64`), and the offline Manifest V3 browser extension are published on [GitHub Releases](https://github.com/codercor/takhrij/releases).

---

## Quick Start

```bash
# Verify literal text (Arabic, Turkish, English, or Latin transliteration)
takhrij check --text "Sahih al-Bukhari 7842: الله لا اله الا هو العزيز الحكيم"

# Scan a Markdown/documentation file and exit 1 on errors (CI / guardrail mode)
takhrij check --file docs/article.md --fail-on-error

# Emit OASIS SARIF 2.1.0 for GitHub Code Scanning
takhrij check --sarif --file docs/article.md --fail-on-error > takhrij.sarif

# Pipe from stdin (`-`)
echo "Ramazan'ın başladığını ilk müjdeleyene cehennem ateşi haramdır." | takhrij check - --lang tr

# Edition-aware offline reference lookup
takhrij lookup 2:255
takhrij lookup bukhari:6306
takhrij lookup muslim:2699        # Arabic edition numbering (returns 2699.01 & 2699.02)
takhrij lookup muslim:seq:6853    # Explicit sequential ID (never silently switches schemes)
takhrij lookup nawawi40:1

# Search 60 canonical Ma'thur duas by occasion, meaning, or transliteration
takhrij dua "anxiety"

# Inspect or validate the Open Mawdu'at Advisory Database (75 TOML entries)
takhrij advisory show MWD-2026-0006
takhrij advisory validate data/advisories
```

> **CLI safety note:** `takhrij check` never silently reads a positional argument as a file path, and refuses to scan an existing filename on disk as literal text (exiting with code `2` and prompting for `--file` or `--text`).

---

## Strict verification and Turkish questions (source build)

```bash
cargo build --release -p takhrij-cli
./target/release/takhrij check --require-verified --json --text "İhlâs, 112/1: قل هو الله أحد"
./target/release/takhrij ask "Gıybet haram mı?" --json
./target/release/takhrij ask "Tâhâ 20:25-28 ne diyor?"
```

Use `check --require-verified` as a textual verification gate. Exit code 0 requires `verified`. Other verdicts return 1 and input errors return 2. A quote found in a different book cannot validate an unavailable attribution (`HAD-REF-UNVERIFIED`). A Muslim citation matching sequential numbering alone gets an edition warning.

The Turkish `ask` engine runs offline without an LLM. It uses Turkish word forms, topic aliases and rules for the question's intent and requested source. It selects statements from [98 topics and 192 authored facts](crates/takhrij-core/assets/facts.tr.json) and checks each supporting excerpt against the local text. The examples in the UI are suggestions. The engine cannot interpret arbitrary prose, issue personal rulings or provide medical advice.

For 76 narrower actions the engine restricts eligible sources and carries that scope into follow-ups. Quoted phrases preserve Turkish spelling. A description can also find a passage through the Turkish translation or a source-linked summary. The hadith collection has no full Turkish translation. See [evaluation results and known limits](bench/QUESTIONS.md) for a breakdown of explanations, passage searches and numbered lookups.

Inspect `status` and `mode` in the JSON output. Both `answered` and `abstained` exit with code 0.

| Mode | Example | Result |
|---|---|---|
| `grounded_answer` | Birinin arkasından konuşmak günah mı? | Claims linked to evidence, here Quran 49:12 |
| `reference` | Tâhâ 20:25-28 ne diyor? | Numbered source texts, no claims |
| `passage_search` | `ara "karınca"` | Word matches in the Turkish Quran translation, no claims |
| `abstained` | Hastayım, oruç tutmalı mıyım? | Reason and optional suggestions, empty claims and evidence |

Each claim's `evidence_index` points to a zero-based entry in `evidence`. The visible citation `[1]` points to index 0. Its `anchor` is a verbatim excerpt from the Turkish verse translation or the Arabic hadith. Each source includes its `locator`. An abstention indicates a limit of the engine's coverage.

### Follow up and replay an answer

The engine stores no conversation history. Pass the previous answer's `topic_id` explicitly. In this example the first question returns `kardeslik` and the follow-up selects Bukhari 13.

```bash
./target/release/takhrij ask "Kardeşlik ile ilgili delil var mı?" --json
q="Peki bununla ilgili hadis var mı?"
./target/release/takhrij ask "$q" --topic kardeslik --json |
  ./target/release/takhrij verify-answer "$q" --topic kardeslik
```

`verify-answer` accepts the full answer JSON via stdin or `--file PATH`. With the same question and context it recomputes the report and compares every field. A match returns `{"valid":true}` and exits 0. A mismatch or abstention exits 1. Malformed input exits 2. Replay checks reproducibility. It cannot authenticate the original prompt or certify a religious interpretation.

For a standalone offline page, build the web WASM bundle into `web/pkg`, run `python3 scripts/build_offline_ask.py` and open `target/takhrij-cevrimdisi.html`. See [the Turkish guide](README.tr.md) for commands.

## What It Checks (v2.0.0 Verification Contract)

| Evidence Class | Diagnostic Code | Verdict | Notes |
|---|---|---|---|
| Exact Quranic verse, consecutive range (up to 10 ayahs), or contiguous excerpt (`>= 3` words) | `QUR-EXACT` | `verified` | Covers all **6,236 / 6,236** Tanzil verses (including 112 Basmala-prefixed openings, 29 single-word verses, and `U+FDF2` ligature). |
| Explicit short-vowel conflict (`fatha`/`damma`/`kasra`) vs Tanzil Uthmani | `QUR-HARAKAT-DIFF` | `caution` | Conservative: warns only when every applicable exact candidate conflicts (handles real corpus pairs like `3:40` vs `3:47`). |
| Corrupted Quranic wording (missing, extra, or substituted words) | `QUR-CORRUPT` | `flagged` | Emits complete word-level `word_diffs` and verbatim Tanzil replacement. |
| Non-consecutive Quranic verses fused into one quotation (`>= 6` words) | `QUR-SPLICED` | `flagged` | Detects 2-verse and multi-verse splices (`>= 3` words per side). |
| Out-of-bounds, reversed, or mismatched Quran / title citation | `QUR-INVALID-REF`, `QUR-REF-MISMATCH` | `flagged` | Supports Latin, Turkish, English, Arabic aliases & Arabic-Indic digits (`٢:٢٩٥`), rejecting technical/non-scriptural false positives (`80:443`, `blood pressure 120:80`, `Psalm 119:105`, `src/lib.rs:123:45`). |
| Exact classical Arabic hadith matn (Bukhari, Muslim, Nawawi 40) | `HAD-VERIFIED` | `verified` | Searches **14,982 lossless, untruncated records**; rejects pure narrator chains (`حدثنا عبد الله بن يوسف`); labels Nawawi 40 neutrally without claiming *Sahih* for *Hasan* entries like #32. |
| Altered Arabic hadith or prophetic dua wording | `HAD-CORRUPT`, `DUA-CORRUPT` | `caution` | Approximate matches **never** return `verified`; always emits `word_diffs`. |
| Exact excerpt omitting preceding negation or qualifying clause | `CONTEXT-OMITTED` | `caution` | Catches e.g. Bukhari #13 missing leading `لا` and `4:43` missing `وأنتم سكارى`, while allowing relative `ما` (`36:52`). |
| Out-of-bounds or mismatched hadith citation | `HAD-FAKE-REF`, `HAD-EDITION-WARN`, `HAD-REF-MISMATCH` | `flagged` / `caution` | Bounds-checks 12 collections and cross-checks cited numbers against embedded Bukhari/Muslim/Nawawi text. |
| Catalogued fabricated dua, baseless attribution, or viral chain hoax | `MWD-FABRICATED`, `MWD-BASELESS`, `MWD-CHAIN-HOAX`, `MWD-MISATTRIBUTED`, `MWD-WEAK-ALT` | `flagged` / `caution` | Sentence-segmented with polarity checks: refutations emit `MWD-MENTION` (`info`), while denials of fabrication or endorsements retain full alerts. |
| Verified quote mixed with unchecked claims or unresolved citations | — | `partially_verified` | Anchored framing grammar prevents a valid verse from masking unchecked claims in the same document. |
| Latin transliteration (`TR` / `EN` / `ID`) phonetic alignment | `PHONETIC-MATCH` | `suggested_match` | Returns canonical Arabic & translations as a suggestion (`match_kind: phonetic_suggested`), never verbatim verification. |
| Unattributed personal prayer or ordinary prose | `DUA-PERSONAL` (or none) | `personal_or_unattributed` | Textual provenance check only; does not flag personal prayers. |

---

## MCP Server Integration

`takhrij mcp` speaks JSON-RPC 2.0 over stdio and negotiates MCP revisions **`2025-11-25`**, `2025-03-26`, and `2024-11-05`. The source build offers 8 tools. The `v2` tag offers 6 and lacks `takhrij_ask` and `takhrij_verify_answer`. For the full set, run `./target/release/takhrij mcp` after building from source or set `command` below to the absolute path of that binary. All 8 tools declare `readOnlyHint: true`, `idempotentHint: true`, and `openWorldHint: false`.

```json
{
  "mcpServers": {
    "takhrij": {
      "command": "takhrij",
      "args": ["mcp"]
    }
  }
}
```

Available tools

- `takhrij_verify` — Full multi-stage verification with spans, diffs, coverage summary, and citations
- `takhrij_ask` — Turkish `question` with optional `previous_topic` for follow-ups
- `takhrij_verify_answer` — Replay the same `question` and optional `previous_topic` with the full parsed `report` object
- `takhrij_lookup_quran` — Verbatim Tanzil Uthmani verse + Pickthall EN & Elmalılı TR translations
- `takhrij_lookup_hadith` — Edition-aware lossless Bukhari / Muslim / Nawawi 40 lookup (`scheme`: `default`, `arabic`, `sequential`)
- `takhrij_search_dua` — Search 60 canonical Ma'thur duas by occasion, title, meaning, or transliteration
- `takhrij_get_advisory` — Fetch scholarly citations and authentic alternatives by `MWD-YYYY-NNNN` ID
- `takhrij_stats` — Embedded corpus and advisory database counts

Official MCP Registry verification token: `mcp-name: io.github.codercor/takhrij`

### Glama MCP Server Listing

[![takhrij MCP server](https://glama.ai/mcp/servers/codercor/takhrij/badge)](https://glama.ai/mcp/servers/codercor/takhrij)

Browse the project on [Glama](https://glama.ai/mcp/servers/codercor/takhrij) or try [MCP Inspector](https://glama.ai/mcp/inspector) before installing.

---

## GitHub Action (CI & Code Scanning)

The action writes a SARIF 2.1.0 file. Uploading that file to GitHub Code Scanning requires a separate workflow step. The action exposes `fail-on-error`. Use the source-built CLI for `--require-verified`.

```yaml
- name: Lint religious citations with takhrij
  uses: codercor/takhrij@v2
  with:
    file: docs/guide.md
    sarif-file: takhrij.sarif
    fail-on-error: true
```

---

## Rust Library (`takhrij-core`)

```toml
[dependencies]
takhrij-core = "2.0"
```

```rust
use takhrij_core::TakhrijEngine;
use takhrij_core::types::{HadithNumberScheme, OverallVerdict};

let engine = TakhrijEngine::global();
let report = engine.verify("Quran 2:255: قُلْ هُوَ ٱللَّهُ أَحَدٌ");
assert_eq!(report.verdict, OverallVerdict::Flagged);

let muslim_2699 = engine.lookup_hadith_records("muslim", "2699", HadithNumberScheme::Default);
assert_eq!(muslim_2699.len(), 2); // 2699.01 (seq 6853) & 2699.02 (seq 6854)
```

---

## Measured Benchmarks & Scope

The [v2.0.0 measurements](bench/RESULTS.md) below describe our own test suites on Apple Silicon. They do not estimate accuracy on unseen text. Suite latencies are medians from a warmed-up MCP session.

To reproduce, run `cargo test --workspace`, `cargo build --release -p takhrij-cli`, then `python3 bench/run_bench.py --all`.

- **Exhaustive Quran Round-Trip:** `6,236 / 6,236` (100.0%)
- **Standard Suite (`bench/dataset.jsonl`):** `150 / 150` | Benign false-accusation: `0.00%` | False-verification: `0.00%` | Steady-state p50: **`0.43 ms`**
- **Adversarial Regression Suite (`bench/adversarial.jsonl`):** `52 / 52` | Benign false-accusation: `0.00%` | False-verification: `0.00%` | Steady-state p50: **`1.08 ms`**
- **WebAssembly (Microsoft Edge headless):** `4.0 MB` `.wasm` | Init: `16–38 ms` | JS heap: `2.2 MB` | Manifest V3 extension verified offline with `0` runtime errors

### Explicit Limitations

- **Textual provenance only:** `takhrij` checks wording and citations against embedded texts; it does not evaluate isnad chains or issue religious rulings (fatwa).
- **Hadith full-text coverage:** Full-text Arabic matching covers **Sahih al-Bukhari** (7,580), **Sahih Muslim** (7,360), and **Forty Hadith of al-Nawawi** (42). The other 9 collections in `data/citations/hadith_collections.toml` receive citation-bounds checks only.
- **Advisory database bounds:** Fabrications outside the 75 TOML entries in `data/advisories/` are not flagged unless they contain corrupted Arabic scripture or invalid citations. Contributions with primary scholarly citations are welcome via pull request.

---

## Live Demo Preview

<p align="center">
  <a href="https://codercor.github.io/takhrij/">
    <img src="web/share.jpg" alt="takhrij offline WebAssembly verifier demo" width="860" />
  </a>
</p>

---

## Data Licenses & Attribution

Code is licensed under the **MIT License** ([LICENSE](LICENSE)). Bundled datasets carry explicit upstream attributions and SHA-256 hashes in [DATA_LICENSES.md](DATA_LICENSES.md):

- **Quran Uthmani Text (6,236 verses):** Verbatim from [Tanzil Project (`tanzil.net`)](https://tanzil.net/), **CC BY 3.0** — modification of the Quranic text is prohibited.
- **Surah Metadata:** Derived from Tanzil Metadata (`quran-data.xml`, CC BY 3.0) + multilingual alias extensions.
- **Quran Translations:** Pickthall (EN, 1930) and Elmalılı Hamdi Yazır (TR) obtained via [Tanzil Translations](https://tanzil.net/trans/). Note that Tanzil's translation portal specifies personal/non-commercial distribution; commercial redistributors should review [DATA_LICENSES.md](DATA_LICENSES.md#translation-redistribution-notice).
- **Classical Arabic Hadiths (14,982 records):** Public-domain classical Arabic matns via [`fawazahmed0/hadith-api@1`](https://github.com/fawazahmed0/hadith-api) (The Unlicense).
- **Open Mawdu'at Advisory Database (75 entries):** Original structured TOML records (CC BY 4.0 / MIT) referencing classical *Mawdu'at* literature and institutional scholarly sources.
