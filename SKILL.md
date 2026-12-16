---
name: takhrij
description: Deterministically verify Quranic verses, classical Arabic hadiths (Bukhari, Muslim, Nawawi 40), Ma'thur duas, citation bounds, and known Mawdu'at fabrications offline before publishing or answering. Use whenever writing, reviewing, or linting content that quotes Arabic scripture, cites Quran/hadith numbers, or checks viral religious forwards.
---

# takhrij — Offline Scripture & Citation Verification Skill

Use `takhrij` whenever an agent or developer needs to verify Quranic verses, classical Arabic hadith quotations, Quran/hadith citation numbers, or widely circulated viral religious claims — instead of relying on LLM memory.

## Installation

```bash
# Homebrew (macOS & Linux)
brew install codercor/takhrij/takhrij

# Cargo (Rust 1.85+)
cargo install takhrij-cli

# Or prebuilt macOS / Linux binary (SHA-256 verified)
curl -fsSL https://raw.githubusercontent.com/codercor/takhrij/main/install.sh | sh

# Agent Skill (skills.sh) / Claude Code plugin marketplace
npx skills add codercor/takhrij
```

## Verification Workflow

1. **Before quoting a Quranic verse or classical hadith**, fetch the verbatim text offline:
   - Quran verse: `takhrij lookup 2:255` (or MCP tool `takhrij_lookup_quran`)
   - Sahih al-Bukhari: `takhrij lookup bukhari:6306` (or MCP tool `takhrij_lookup_hadith`)
   - Sahih Muslim (Arabic edition numbering, default): `takhrij lookup muslim:2699` (returns all sub-variants `2699.01`, `2699.02`)
   - Sahih Muslim (explicit sequential ID): `takhrij lookup muslim:seq:6853`
   - Forty Hadith of al-Nawawi: `takhrij lookup nawawi40:1`

2. **Before emitting a response or merging documentation containing scriptural quotes or citations**, run the offline linter:
   - Inline text: `takhrij check --require-verified --json --text "<response>"` (or MCP tool `takhrij_verify`)
   - File / CI SARIF 2.1.0: `takhrij check --sarif --file docs/article.md --fail-on-error`
   - Trilingual (`tr`/`en`/`ar`) V2 reference lookup, exact-quote search, and cryptographic replay: `takhrij ask-v2` / `takhrij verify-answer-v2` (or MCP tools `takhrij_ask_v2` and `takhrij_verify_answer_v2`, part of the 10 read-only MCP `2025-11-25` tools)

3. **Respect the v2.5.0 verification contract:**
   - `verified`: Every substantive quote matched verbatim/orthographically against embedded primary texts.
   - `partially_verified`: At least one quote matched, but unchecked claims or unresolved citations remain — inspect the uncovered text.
   - `caution`: Vocalization difference (`QUR-HARAKAT-DIFF`), omitted negation/qualification (`CONTEXT-OMITTED`), altered hadith/dua wording (`HAD-CORRUPT`/`DUA-CORRUPT`), or weak wording with an authentic alternative (`MWD-WEAK-ALT`). Never treat `caution` as verified.
   - `flagged`: Corrupted/spliced Quranic text, out-of-bounds or mismatched citation, or catalogued Mawdu'/hoax advisory — fix using the returned `canonical_arabic`, `word_diffs`, or `suggestion_en`.
   - `suggested_match`: Phonetic alignment from Latin transliteration (`PHONETIC-MATCH`). Always verify against the returned canonical Arabic text before citing verbatim.

## Explicit Scope & Limitations

- Performs textual provenance and citation-bounds checks only; never issues religious rulings (fatwa).
- Full Arabic matn matching covers Sahih al-Bukhari (7,580), Sahih Muslim (7,360), and Forty Hadith of al-Nawawi (42). The other 9 collections in `data/citations/hadith_collections.toml` receive citation-bounds checks only.
- Uncatalogued fabrications outside the 75 TOML advisories in `data/advisories/` are not flagged unless they contain corrupted Arabic scripture or invalid citations.
