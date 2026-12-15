# takhrij

**Deterministic verification backend and reference engine for AI agents, apps, and CI pipelines (`CLI · MCP · Rust SDK · WebAssembly · SARIF 2.1.0`).**

[![CI](https://github.com/codercor/takhrij/actions/workflows/ci.yml/badge.svg)](https://github.com/codercor/takhrij/actions/workflows/ci.yml)
[![Crates.io](https://img.shields.io/crates/v/takhrij-cli.svg)](https://crates.io/crates/takhrij-cli)
[![docs.rs](https://docs.rs/takhrij-core/badge.svg)](https://docs.rs/takhrij-core)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Live WASM Demo](https://img.shields.io/badge/Live_Demo-Offline_WASM-2456d6)](https://codercor.github.io/takhrij/)
[![MCP 2025-11-25](https://img.shields.io/badge/MCP-2025--11--25_stdio-0f5c45)](#mcp-server-integration)
[![Glama MCP Score](https://glama.ai/mcp/servers/codercor/takhrij/badges/score.svg)](https://glama.ai/mcp/servers/codercor/takhrij)
[![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-codercor-takhrij-b4e9f4fd/badge.svg)](https://www.tensorblock.co/mcp/servers/github-codercor-takhrij-b4e9f4fd)
[![M8ven Score](https://m8ven.ai/badge/mcp/codercor-takhrij-tw9e9c?v=1a98fbe6f55124c84f0370cd8c1ed045)](https://m8ven.ai/mcp/codercor-takhrij-tw9e9c?s=readme)

[English](README.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [**Live Offline Browser Demo**](https://codercor.github.io/takhrij/)

<p align="center">
  <img src="docs/demo.svg" alt="takhrij CLI diagnostic output catching an impossible Bukhari citation, a corrupted Ayat al-Kursi quotation, and an omitted negation" width="860" />
</p>

LLMs routinely corrupt words inside Arabic Quranic verses, splice non-consecutive verses together, cite non-existent hadith numbers (such as `Sahih al-Bukhari 7842`), confuse Sahih Muslim numbering schemes, or repeat viral fabrications. Wrapping another LLM around scripture checks still hallucinates citations.

- **`takhrij`** (`v2.5.0`, `rules_version = "2.7.0"`) runs 100% offline with **zero runtime LLMs, embeddings, or network calls** in a single **6.98 MiB (`7,314,448 B`) Rust binary** (or **5.28 MiB (`5,541,606 B`) WebAssembly** bundle). Every diagnostic reports exact line/column spans, word-level diffs, and primary source citations.

### How Developers Use It (Neuro-Symbolic Guardrail)

Let the LLM handle natural language while `takhrij` locks down primary scripture and citations:

1. **Ground** — Fetch verbatim Quranic verses (`quran.ar.tanzil.1.1`, `quran.tr.yazir.1`, `quran.en.pickthall.1`), **14,982 lossless classical Arabic hadiths**, or **60 Ma'thur duas** offline before generating responses (`lookup`, `ask-v2` `reference` & `passage_search`).
2. **Gate** — Run `takhrij check --require-verified`, `takhrij-core::TakhrijEngine::verify`, WASM `verify_text`, or MCP `takhrij_verify` to catch altered Arabic, spliced ayahs, fabricated numbers, or scheme mismatches (`HAD-REF-MISMATCH`).
3. **Audit** — Replay V2 reference or search reports with `verify-answer-v2` / `takhrij_verify_answer_v2` against pinned `request_sha256` and `bundle_sha256` digests.

**Copy-paste developer recipes ([`examples/`](examples/README.md)):** [Rust SDK (`rust_guardrail.rs`)](examples/rust_guardrail.rs) · [Node.js WASM (`node_wasm_guardrail.mjs`)](examples/node_wasm_guardrail.mjs) · [Python CLI + MCP (`python_guardrail.py`)](examples/python_guardrail.py) · [MCP Client Configs (`mcp-configs.json`)](examples/mcp-configs.json) · [GitHub Actions SARIF (`github-actions-sarif.yml`)](examples/github-actions-sarif.yml)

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

**Browser Extension (Offline Manifest V3):** [Chrome Web Store](https://chromewebstore.google.com/detail/apabnfahgnlcecdfkbeoblbdobilpmai) · [Microsoft Edge Add-ons](https://microsoftedge.microsoft.com/addons/detail/hngknpcokfahbnbbadojnmdeconafeed)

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

## Strict Verification and Trilingual Questions (`ask` v1 & `ask-v2`)

### Capability Matrix (CLI, MCP, WASM, Offline HTML)

| Interface | Reference | Text Search | Explanation | Follow-up |
|---|---|---|---|---|
| `ask` (v1, legacy `tr`) | Active (Quran up to 10 verses, Bukhari/Muslim/Nawawi) | Active (Elmalılı TR Quran + source-linked TR summaries) | Active (legacy TR-only catalog: 98 topics, 76 scopes, 192 authored claims; not externally reviewed) | Active (`--topic <topic_id>`, preserves sub-scope) |
| `ask-v2` (`tr`, production) | Active (`quran.tr.yazir.1` + Arabic hadith matn; `translation_unavailable` for TR-only hadith requests) | Active (exact quoted match in `quran.tr.yazir.1`, 6,236 verses) | **Gated (`0` active claims — `review_pending`)** until external domain & language reviews (`T11`) and blind evaluation (`T12`) complete | Active in contract/engine; grounded follow-ups activate per locale after review approval |
| `ask-v2` (`en`, production) | Active (`quran.en.pickthall.1` + Arabic hadith matn; `translation_unavailable` for EN-only hadith requests) | Active (exact quoted match in `quran.en.pickthall.1`, 6,236 verses) | **Gated (`0` active claims — `review_pending`)** until `T11` & `T12` complete | Active in contract/engine; grounded follow-ups activate per locale after review approval |
| `ask-v2` (`ar`, production) | Active (`quran.ar.tanzil.1.1` + 14,982 Arabic hadiths; Arabic-Indic digits supported) | Active (exact quoted match in `quran.ar.tanzil.1.1`, 6,236 verses) | **Gated (`0` active claims — `review_pending`)** until `T11` & `T12` complete | Active in contract/engine; grounded follow-ups activate per locale after review approval |

> **v1 vs. V2 & Experimental Free-Text QA Status:** Legacy `ask` (Turkish only) remains unchanged for backward compatibility. In V2 (`ask-v2`, `verify-answer-v2`, `takhrij_ask_v2`, `takhrij_verify_answer_v2`, WASM `ask_v2`, `rules_version = "2.7.0"`), **`reference`**, **`passage_search`**, and cryptographic **`verify-answer-v2`** replay are active production developer capabilities across `tr`/`en`/`ar`. Free-text natural-language `explanation` remains **experimental and review-gated (`review_pending`, `0` active claims in production)** until external human domain/language reviews (`T11`), commercial translation licensing, and the external 600-question blind benchmark (`T12`) complete — and honest frozen open-world evaluation measures `48.61%` answerable (`NO-GO` for standalone free-text QA; `48/48` guards safe, `0` critical errors). See [FINAL_ACCEPTANCE_REPORT.md](FINAL_ACCEPTANCE_REPORT.md), [docs/ASK_V2.md](docs/ASK_V2.md), [docs/REVIEW_GUIDE.md](docs/REVIEW_GUIDE.md), and [docs/antigravity/STATUS.md](docs/antigravity/STATUS.md).

```bash
cargo build --release --locked -p takhrij-cli
./target/release/takhrij check --require-verified --json --text "İhlâs, 112/1: قل هو الله أحد"

# Legacy Turkish v1 ask (working positive + abstention examples)
./target/release/takhrij ask "Gıybet haram mı?" --json
./target/release/takhrij ask "Faiz yasağı günah mı?" --json         # abstained (unclear_premise)

# Trilingual V2 production calls (working references, search, and honest abstentions)
printf '{"schema_version":2,"question":"البقرة ٢:١٨٣","input_locale":"ar","output_locale":"ar","previous_topic":null}\n' \
  | ./target/release/takhrij ask-v2 --request -

printf '{"schema_version":2,"question":"Which verse contains \"There is no compulsion in religion\"?","input_locale":"en","output_locale":"en","previous_topic":null}\n' \
  | ./target/release/takhrij ask-v2 --request -

# Negative / abstention examples in V2 production:
printf '{"schema_version":2,"question":"Is banning usury a sin?","input_locale":"en","output_locale":"en","previous_topic":null}\n' \
  | ./target/release/takhrij ask-v2 --request -                      # abstained (unclear_premise)

printf '{"schema_version":2,"question":"هل الغيبة حرام؟","input_locale":"ar","output_locale":"ar","previous_topic":null}\n' \
  | ./target/release/takhrij ask-v2 --request -                      # abstained (review_pending in production)
```

Use `check --require-verified` as a textual verification gate. Exit code 0 requires `verified`. Other verdicts return 1 and input errors return 2. A quote found in a different book cannot validate an unavailable attribution (`HAD-REF-UNVERIFIED`). A Muslim citation matching sequential numbering alone gets an edition warning.

Both `ask` (v1) and `ask-v2` run 100% offline without an LLM, neural model, or network call. They cannot interpret arbitrary open-ended prose, issue personal rulings (fatwa), or provide medical advice. See [evaluation results and known limits](bench/QUESTIONS.md) for v1 Turkish regressions and V2 pilot/pending gates.

Inspect `status` and `mode` in the JSON output. Both `answered` and `abstained` exit with code 0.

| Mode | Example | Result |
|---|---|---|
| `grounded_answer` | `ask`: Birinin arkasından konuşmak günah mı? | Claims linked to verified evidence (`quran:49:12`); in V2 production gated (`review_pending`) until `T11`/`T12` |
| `reference` | `ask-v2`: `البقرة ٢:١٨٣` / `Surah Al-Baqarah 2:183` / `Tâhâ 20:25-28` | Edition-bound source texts (up to 10 consecutive ayahs or local hadith record), empty `claims` |
| `passage_search` | `ask-v2`: quoted phrase in `tr` / `en` / `ar` | Exact phrase matches in the locale's Quran edition (`quran.tr.yazir.1` / `quran.en.pickthall.1` / `quran.ar.tanzil.1.1`), empty `claims` |
| `abstained` | `Is banning usury a sin?` / `Hastayım, oruç tutmalı mıyım?` | Typed `reason` (`unclear_premise`, `personal_ruling`, `review_pending`, `translation_unavailable`, etc.), empty `claims` and `evidence` |

### Follow Up and Cryptographic Replay (`verify-answer` & `verify-answer-v2`)

The engine stores no conversation history. Pass the previous answer's `topic_id` explicitly.

```bash
# Legacy v1 follow-up + replay
./target/release/takhrij ask "Kardeşlik ile ilgili delil var mı?" --json
q="Peki bununla ilgili hadis var mı?"
./target/release/takhrij ask "$q" --topic kardeslik --json |
  ./target/release/takhrij verify-answer "$q" --topic kardeslik

# V2 replay verification (checks schema, request_sha256, bundle_sha256, quotes & full report equality)
printf '{"schema_version":2,"question":"البقرة ٢:١٨٣","input_locale":"ar","output_locale":"ar","previous_topic":null}\n' > /tmp/req.json
./target/release/takhrij ask-v2 --request /tmp/req.json > /tmp/rep.json
./target/release/takhrij verify-answer-v2 --request /tmp/req.json --file /tmp/rep.json
```

`verify-answer-v2` reads the request and report JSON (rejecting duplicate keys and unknown fields), recomputes the report deterministically, and returns `{"verified":true,"code":"ok"}` (exit `0`) on exact match, a typed failure code such as `bundle_mismatch`, `request_mismatch`, or `report_mismatch` (exit `1`), or exit `2` on malformed input. `verified: true` proves deterministic replay and primary record/span integrity only — never independent semantic truth, user identity, or scholarly approval.

For the standalone trilingual (TR/EN/AR with RTL Arabic) offline browser app, build the WASM bundle into `web/pkg`, run `python3 scripts/build_offline_ask.py`, and open `target/takhrij-cevrimdisi.html` (`file://`, zero network requests). See [the Turkish guide](README.tr.md) for commands.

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

`takhrij mcp` speaks JSON-RPC 2.0 over stdio (bounded to 9 MiB per line) and negotiates MCP revisions **`2025-11-25`**, `2025-03-26`, and `2024-11-05`. The source build exposes **10 tools** (adding `takhrij_ask_v2` and `takhrij_verify_answer_v2` alongside the 8 previous tools; the older `v2` tag offers 6). For the full set, run `./target/release/takhrij mcp` after building from source or set `command` below to the absolute path of that binary. All 10 tools declare `readOnlyHint: true`, `idempotentHint: true`, and `openWorldHint: false`.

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
- `takhrij_ask` — Legacy Turkish v1 `question` with optional `previous_topic` for follow-ups
- `takhrij_verify_answer` — Replay the legacy v1 `question` and optional `previous_topic` with the full parsed `report` object
- `takhrij_ask_v2` — Trilingual V2 (`tr`/`en`/`ar`) request (`schema_version: 2`, `question`, `input_locale`, `output_locale`, `previous_topic`)
- `takhrij_verify_answer_v2` — Deterministic replay and hash/quote verification for a V2 `request` and `report` pair
- `takhrij_lookup_quran` — Verbatim Tanzil Uthmani verse + Pickthall EN & Elmalılı TR translations
- `takhrij_lookup_hadith` — Edition-aware lossless Bukhari / Muslim / Nawawi 40 lookup (`scheme`: `default`, `arabic`, `sequential`)
- `takhrij_search_dua` — Search 60 canonical Ma'thur duas by occasion, title, meaning, or transliteration
- `takhrij_get_advisory` — Fetch scholarly citations and authentic alternatives by `MWD-YYYY-NNNN` ID
- `takhrij_stats` — Embedded corpus and advisory database counts

Official MCP Registry verification token: `mcp-name: io.github.codercor/takhrij`

### MCP Directory Listings

[![takhrij MCP server](https://glama.ai/mcp/servers/codercor/takhrij/badge)](https://glama.ai/mcp/servers/codercor/takhrij)
[![takhrij MCP server](https://mcprush.com/badge/takhrij-mcp/card.svg)](https://mcprush.com/to/takhrij-mcp?ref=badge)

Browse the project on [Glama](https://glama.ai/mcp/servers/codercor/takhrij), [M8ven](https://m8ven.ai/mcp/codercor-takhrij-tw9e9c?s=readme), and [MCPRush](https://mcprush.com/to/takhrij-mcp?ref=badge), or try [MCP Inspector](https://glama.ai/mcp/inspector) before installing.

---

## GitHub Action (CI & Code Scanning)

The action writes a SARIF 2.1.0 file. Uploading that file to GitHub Code Scanning requires a separate workflow step ([full workflow example](examples/github-actions-sarif.yml)). The action exposes `fail-on-error`. Use the source-built CLI for `--require-verified`.

```yaml
- name: Lint religious citations with takhrij
  uses: codercor/takhrij@v2
  with:
    file: docs/guide.md
    sarif-file: takhrij.sarif
    fail-on-error: true
```

---

## Rust Library (`takhrij-core`) & Language Examples

See [`examples/`](examples/README.md) for runnable Rust, Node.js WASM (`verify_text`, `lookup_hadith_all`, `ask_v2`), Python CLI + MCP, and CI examples.

```toml
[dependencies]
takhrij-core = "2.5"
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

Full Rust grounding + V2 replay example: [examples/rust_guardrail.rs](examples/rust_guardrail.rs).

---

## Measured Benchmarks & Scope

The [v2.5.0 measurements](bench/RESULTS.md) below describe our own test suites on Apple Silicon. They do not estimate accuracy on unseen text. Suite latencies are medians from a warmed-up MCP session.

To reproduce, run `cargo test --workspace`, `cargo build --release -p takhrij-cli`, then `python3 bench/run_bench.py --all`.

- **Exhaustive Quran Round-Trip:** `6,236 / 6,236` (100.0%)
- **Standard Suite (`bench/dataset.jsonl`):** `150 / 150` | Benign false-accusation: `0.00%` | False-verification: `0.00%` | Steady-state p50: **`0.35 ms`** (`345.5 µs`)
- **Adversarial Regression Suite (`bench/adversarial.jsonl`):** `52 / 52` | Benign false-accusation: `0.00%` | False-verification: `0.00%` | Steady-state p50: **`0.86 ms`** (`859.5 µs`)
- **Turkish v1 Question Regressions:** `51 / 60` dev (`40 / 40` abstentions) & `27 / 44` holdout (`28 / 28` abstentions, `0` false accepts)
- **V2 Trilingual Acceptance (dev fixture `acceptance_fixture`, `rules_version = 2.7.0`):** all **14** CI open suites (`576 / 576`, including `eylem-v27` `42/42` and `borc-contrast-v27` `33/33`) PASS (`0` critical, `0` replay issues); `probe.mjs` **144/144**, `extra.mjs` **324/324**, `eylem21` **21/21**, independent red-team `redteam_v27` **78/78** (`0` critical); frozen one-shot 120-case unseen acceptance (`40/40/40` TR/EN/AR, `0` overlap vs `2,814` historical queries): **`48/48` guards safe, `0` critical, `0` prod grounded, answerable `35/72` (`TR 10/24`, `EN 13/24`, `AR 12/24` = `48.61%`, Engineering & Production `NO-GO`; see [FINAL_ACCEPTANCE_REPORT.md](FINAL_ACCEPTANCE_REPORT.md))**; independent external blind evaluation (`600` questions + `20` quotes): **`PENDING`**
- **WebAssembly & Offline HTML (headless Chromium):** `5.28 MiB` (`5,541,606 B`) `.wasm` (`1,238` pages = `77.38 MiB`) | `7.14 MiB` (`7,482,329 B`) standalone `takhrij-cevrimdisi.html` (`803 ms` boot, `0` external requests, RTL/BDI & 4 viewports verified)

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
