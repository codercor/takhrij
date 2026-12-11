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

# 2. Run Rust tests & 100-case CrossLingual-Takhrij-Bench
cargo test --workspace
python3 bench/run_bench.py
```

## Contributing Code

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
wasm-pack build crates/takhrij-wasm --release --target web --out-dir ../../web/pkg
```
