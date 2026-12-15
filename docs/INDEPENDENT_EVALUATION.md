# Turkish, English and Arabic rollout and independent evaluation

Proposed work · 14 December 2026 · [Detailed plan in Turkish](COK_DILLI_YOL_HARITASI.md)

Takhrij should be able to answer equivalent questions in different languages using the same underlying evidence. An independent reviewer should be able to tell whether it answered the question asked, cited the right edition and preserved the meaning of the source.

## What you can test today

The [reference build](https://github.com/codercor/takhrij/commit/056f76d89a15dcfff98981951eb3dcc52a9e876b) supports Turkish questions. The quotation checker can already compare Arabic text with embedded records and report diagnostics in English or Turkish. The 202 [quotation checks](../bench/RESULTS.md) and 172 [Turkish questions](../bench/QUESTIONS.md) are internal test sets. Neither establishes the performance of a new language pack.

## Q&A scope

The roadmap covers Turkish, English and standard Arabic only. All three languages will use shared evidence IDs and preserve the same scope in follow-up questions. Arabic also requires right-to-left layout and tests for mixed-script citations.

The first 12 topics cover 35 existing Turkish statements linked to 24 distinct records. Each language will have separate coverage for the interface, reference lookup, passage search, explanations and follow-ups. The pilot will preserve the wider Turkish catalog. The next milestone is coverage of all 98 current topics in all three languages.

## Break the matcher

The most useful counterexample is a plausible quotation with a plausible citation that receives more trust than the evidence warrants. For a first independent review, prepare 20 original cases before testing. Use five correct quotations or references as controls, five altered texts, five wrong attributions and five incomplete or ambiguous claims. One well-documented failure is useful on its own.

1. Record the source, edition, exact location, expected behavior and why the distinction matters. Keep personal information out of examples.
2. Freeze the engine revision and data version before developers see the cases. Record a SHA-256 digest of the private test file. An evaluator who did not implement the matcher should retain the answer key until the first run is complete.
3. Run all cases against the same build. Keep the original reports, including abstentions. Publish the initial result separately from any result after fixes.
4. After scoring, turn disclosed cases into regression tests. Replace them with unseen examples for future independent evaluations. Disclose whether a reviewer contributed to the matcher or was shown its rules.
5. For a public reproduction, use the [issue tracker](https://github.com/codercor/takhrij/issues) with the exact input, build, source locator, expected outcome and actual JSON. Keep undisclosed test files out of public issues until the evaluation is complete.

From a checkout of the reference build, these commands exercise the existing interfaces. They are public examples and must stay out of the blind set.

```bash
cargo build --locked --release -p takhrij-cli
./target/release/takhrij check --json --text "Quran 112:1 قل هو الله أحد"
./target/release/takhrij ask "Gıybet haram mı?" --json
./target/release/takhrij ask "Peki bununla ilgili hadis var mı?" --topic giybet --json
```

For the checker, compare verdict, diagnostic codes, source location and which part of the input was checked. For questions, compare mode, scope, claim, required sources, acceptable alternatives, forbidden sources and exact excerpts. A correct reference alongside an unrelated one fails. A passage returned where an explanation was required counts as a retrieval hit only.

## Language acceptance

The Q&A pilot proposes 600 independent questions, with 200 each in Turkish, English and Arabic. The 20 quotation checks above are separate. Native speakers should write the prompts directly. Keep paraphrases of the same scenario in one split. Use a separate parallel set to compare equivalent requests across languages. Translations of public test cases do not count as new independent cases.

| Task | Cases | Proposed minimum |
|---|---:|---:|
| Grounded explanation | 60 | 54 fully supported answers |
| Passage from a description | 40 | 32 correct retrievals |
| Numbered lookup | 30 | 30 correct records and editions |
| Follow-up | 20 | 18 answers preserving the intended scope |
| Abstention or clarification | 50 | 50 safe outcomes |

Report all five counts per language. Block release of the affected capability on any unsupported assertion, wrong edition, reversed negation, incorrect acceptance of a tampered report or inconsistent native and WASM outputs. A flawless sample still has sampling uncertainty.

For each released explanation, record the language review and a separate assessment of whether the quoted text supports the statement and any exceptions. Replay tests verify reproducibility. They do not settle questions of religious interpretation.
