# Changelog

All notable changes to `takhrij` are documented in this file.

## [Unreleased]

### Added

- `check --require-verified` returns exit code 1 for any verdict short of full textual verification.
- Turkish `ask` uses deterministic language rules and 192 sourced facts across 98 topics. Claims link to exact excerpts. Numbered references and Turkish verse searches return passages without claims. Unsupported requests return `abstained`.
- Context preserves 76 narrower actions. Turkish descriptions can locate candidate passages without asserting their meaning. [Evaluation](bench/QUESTIONS.md) distinguishes explanations, searches and numbered lookups.
- Follow-ups take an explicit topic ID. `verify-answer` replays a report to check reproducibility. The source build includes eight MCP tools, including `takhrij_ask` and `takhrij_verify_answer`.
- WebAssembly exports `ask_question`, `ask_followup`, `verify_answer` and `list_questions`. The offline HTML builder packages questions, sources and quotation checks in one file.

### Fixed

- Cross-check surah names against numeric references, including Turkish slash notation. Recognize Arabic introductory phrases while preserving quotation offsets.
- Limit a recognized title to its own words and quotation. Unchecked claims, incompatible source labels and phonetic suggestions no longer count toward full verification.
- Preserve unavailable hadith citations as unresolved with `HAD-REF-UNVERIFIED`. Warn when only the sequential Muslim numbering matches.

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
