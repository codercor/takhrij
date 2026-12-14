# Contributing to `takhrij`

Thank you for helping protect scriptural integrity and fight religious misinformation!

## Adding an Entry to the Open Mawdu'at Advisory Database

Anyone can open a Pull Request adding a new `data/advisories/MWD-YYYY-NNNN.toml` file (inspired by [RustSec](https://rustsec.org/)).

### Strict Scholarly Policy (Required for Merge)
1. **No Sectarian or Fiqh Disputes:** Only submit entries concerning **textual provenance, attribution accuracy, viral chain-message hoaxes, or consensus hadith criticism (*takhrij*)**. Do not submit legitimate differences of juristic (*fiqh*) or theological opinion.
2. **Primary Citations Required:** Cite at least one verifiable classical hadith critic (e.g., Ibn al-Jawzi *al-Mawdu'at*, al-Suyuti *al-La'ali*, al-Sakhawi *al-Maqasid al-Hasanah*, al-Ajluni *Kashf al-Khafa*, Ali al-Qari *al-Asrar al-Marfu'ah*, al-Albani *Silsilah al-Da'ifah*) and/or recognized scholarly institution (TDV İslam Ansiklopedisi, Diyanet DİYK, etc.).
3. **Separate Attribution from Personal Dua:** If a wording has a sound meaning despite lacking a prophetic chain, explain that neutrally and include an `authentic_alternative_en` and `authentic_alternative_tr`.
4. **Tight Patterns (Zero False Positives):** Keep `latin_patterns`, `arabic_patterns`, and `keyword_groups` specific so ordinary personal prayers are never falsely flagged.

### Local Validation Before Opening a PR

```bash
# 1. Validate TOML schema, unique IDs, citations, and detection rules
cargo run -p takhrij-cli -- advisory validate data/advisories

# 2. Run Rust tests and both verification suites using a fresh CLI build
cargo test --workspace
cargo build --release -p takhrij-cli
python3 bench/run_bench.py --all
```

## Contributing Turkish questions

Edit [facts.tr.json](crates/takhrij-core/assets/facts.tr.json). Each topic has a stable `id`, a Turkish `label`, topic `aliases`, a UI `example` and typed `facts`. The parser uses [Turkish rules](crates/takhrij-core/src/questions/language.rs). Examples and [legacy questions](crates/takhrij-core/tests/fixtures/legacy_questions.json) serve discovery and regression testing only.

Use `scopes` when some aliases describe a narrower action. Each scope has a local `id`, a Turkish `label`, its own `aliases`, an allowlist of `sources` from the parent and optional `kinds` to distinguish statements in the same record. Move the narrow aliases out of the parent. Clients must preserve the complete returned `topic_id` for follow-ups. Include a test where a source valid for the parent is unavailable for the narrower action.

For each fact, give the Turkish `text`, its `kind`, one `source` such as `{"quran":[49,12]}` or `{"hadith":["bukhari","13"]}` and an exact `anchor` from the Turkish verse translation or Arabic hadith. Explain how the excerpt supports the statement. Automated replay checks the report's integrity. Interpretation still needs human review.

Add a paraphrase and a similar unsupported request to [the question tests](crates/takhrij-core/tests/questions.rs). Check source restrictions, negation, personal circumstances, missing follow-up context and altered evidence. A passage search should return zero claims. An abstention should also return zero sources.

## Contributing Code

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
wasm-pack build crates/takhrij-wasm --release --target web --out-dir ../../web/pkg
cargo build --locked --release -p takhrij-cli
python3 bench/run_questions.py --min-hits 51
python3 bench/run_questions.py --dataset bench/questions-holdout.tr.jsonl --min-hits 26
node scripts/check_wasm.mjs ./target/release/takhrij
python3 scripts/build_offline_ask.py
```
