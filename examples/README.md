# Takhrij Developer Integration Examples

`takhrij` is a **deterministic, zero-LLM verification backend** (`CLI · MCP · Rust SDK · WebAssembly · SARIF 2.1.0`).
In AI applications and pipelines, let the LLM handle natural language while `takhrij` enforces verbatim primary sources, edition-aware hadith numbering, fabricated narration (`Mawdu'at`) checks, and SHA-256 replay verification:

1. **Ground** — Fetch exact Quranic verses, 14,982 lossless classical Arabic hadiths, or 60 canonical duas offline before generating text.
2. **Gate** — Run `takhrij check --require-verified`, `verify_text`, or MCP `takhrij_verify` to block altered Arabic words, spliced verses, out-of-bounds hadith numbers, and known fabrications.
3. **Audit** — Replay V2 reference or search reports with `verify-answer-v2` / `takhrij_verify_answer_v2` against pinned `request_sha256` and `bundle_sha256` digests.

## Recipes

| Recipe | Runtime | What It Demonstrates | Command |
|---|---|---|---|
| [rust_guardrail.rs](rust_guardrail.rs) | Rust (`takhrij-core = "2.5"`) | Pre-generation grounding, post-LLM verification gate, V2 reference lookup + replay | Add `takhrij-core = "2.5"` to `Cargo.toml` |
| [node_wasm_guardrail.mjs](node_wasm_guardrail.mjs) | Node.js ESM + WASM (0 npm deps) | Offline `verify_text`, `lookup_quran`, `lookup_hadith_all`, `ask_v2`, `verify_answer_v2`, `v2_bundle_info` | `node examples/node_wasm_guardrail.mjs` |
| [python_guardrail.py](python_guardrail.py) | Python 3 stdlib + CLI / MCP | `--require-verified` subprocess gate + persistent MCP `2025-11-25` stdio tool calls | `python3 examples/python_guardrail.py` |
| [mcp-configs.json](mcp-configs.json) | MCP Clients | Ready-to-paste configs for Claude Desktop, Cursor, Claude Code, Gemini CLI | Copy the client block into your MCP config |
| [github-actions-sarif.yml](github-actions-sarif.yml) | GitHub Actions CI | Fail PRs on religious citation errors and upload OASIS SARIF 2.1.0 to Code Scanning | Copy into `.github/workflows/takhrij.yml` |

> **Note:** Build the release CLI (`cargo build --release --locked -p takhrij-cli`) before running `python_guardrail.py`, and build the WASM bundle (`wasm-pack build crates/takhrij-wasm --release --target web --out-dir ../../web/pkg -- --locked`) if `web/pkg/` is not yet present.
