# Security Policy

## Scope

`takhrij` is an offline Rust CLI, library, MCP stdio server, and WebAssembly verifier. It makes zero outbound network calls during verification and does not execute arbitrary code or dynamic templates.

Security-sensitive areas include:
- Parsing untrusted input in `takhrij check`, `takhrij mcp` (JSON-RPC 2.0 stdio), and WebAssembly (`takhrij-wasm`)
- Denial-of-service / catastrophic backtracking / panic on malformed UTF-8, pathological inputs, or oversized JSON-RPC frames
- Release artifact integrity (`SHA256SUMS.txt`), `install.sh`, and `action.yml`
- Integrity of embedded Tanzil Quran text and pinned classical hadith datasets (`DATA_LICENSES.md`)

## Supported Versions

| Version | Supported |
|---|---|
| `2.0.x` | Yes |
| `< 2.0.0` | No (upgrade to `2.0.0+`) |

## Reporting a Vulnerability

Please report security issues privately using GitHub Security Advisories:
- Open a private report at: https://github.com/codercor/takhrij/security/advisories/new

Include reproduction steps, affected version, and minimal input triggering the issue. We aim to acknowledge reports within 72 hours.
