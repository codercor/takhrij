//! Standards-compliant JSON-RPC 2.0 Model Context Protocol (MCP) stdio server.
//! Plugs directly into Claude Desktop, Cursor, Antigravity, Codex, OpenCode, etc.

use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use takhrij_core::TakhrijEngine;

pub fn run_mcp_stdio() -> io::Result<()> {
    let engine = TakhrijEngine::global();
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line_res in stdin.lock().lines() {
        let line = line_res?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                });
                writeln!(out, "{err_resp}")?;
                out.flush()?;
                continue;
            }
        };

        let id = req.get("id").cloned();
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");

        // JSON-RPC notifications (no `id`) must not receive a response
        if id.is_none() {
            continue;
        }
        let id = id.unwrap();

        let response = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": {
                        "tools": {}
                    },
                    "serverInfo": {
                        "name": "takhrij",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            }),
            "ping" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {}
            }),
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "tools": [
                        {
                            "name": "takhrij_verify",
                            "description": "Deterministically verify any Arabic, Turkish, English, or transliterated text (Quranic verses, Ma'thur duas, Hadith citations, or full LLM output) for corrupted scripture, spliced verses, fabricated citations, and known Mawdu'at/viral fake duas.",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "text": {
                                        "type": "string",
                                        "description": "Text to verify or lint."
                                    }
                                },
                                "required": ["text"]
                            }
                        },
                        {
                            "name": "takhrij_lookup_quran",
                            "description": "Look up a verbatim Tanzil Uthmani Quran verse by surah (1-114) and ayah number, returning Arabic text plus English (Pickthall) and Turkish (Elmalili) translations.",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "surah": { "type": "integer", "minimum": 1, "maximum": 114 },
                                    "ayah": { "type": "integer", "minimum": 1 }
                                },
                                "required": ["surah", "ayah"]
                            }
                        },
                        {
                            "name": "takhrij_lookup_hadith",
                            "description": "Look up a classical public-domain Arabic Sahih Hadith matn offline from Sahih al-Bukhari ('bukhari'), Sahih Muslim ('muslim'), or Forty Hadith of al-Nawawi ('nawawi40').",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "collection": { "type": "string", "description": "Collection ID or alias: bukhari, muslim, or nawawi40" },
                                    "number": { "type": "integer", "minimum": 1 }
                                },
                                "required": ["collection", "number"]
                            }
                        },
                        {
                            "name": "takhrij_search_dua",
                            "description": "Search verified canonical Ma'thur duas (Quranic Rabbana & Sahih/Hasan prophetic supplications) by occasion, meaning, or phonetic Latin transliteration.",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "query": {
                                        "type": "string",
                                        "description": "Topic, occasion (e.g. 'anxiety', 'debt', 'morning'), meaning, or transliteration."
                                    }
                                },
                                "required": ["query"]
                            }
                        },
                        {
                            "name": "takhrij_get_advisory",
                            "description": "Retrieve full scholarly details, citations, and authentic alternatives for a CVE-style Open Mawdu'at advisory ID (e.g. MWD-2026-0006).",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "id": { "type": "string", "description": "Advisory ID such as MWD-2026-0006" }
                                },
                                "required": ["id"]
                            }
                        },
                        {
                            "name": "takhrij_stats",
                            "description": "Return statistics about the embedded Quran, Ma'thur dua, Hadith collection, and Open Mawdu'at advisory corpus.",
                            "inputSchema": {
                                "type": "object",
                                "properties": {}
                            }
                        }
                    ]
                }
            }),
            "tools/call" => {
                let params = req.get("params").cloned().unwrap_or(Value::Null);
                let tool_name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                let result_val = dispatch_tool(engine, tool_name, &args);
                match result_val {
                    Ok(payload) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{
                                "type": "text",
                                "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
                            }]
                        }
                    }),
                    Err(err_msg) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "isError": true,
                            "content": [{
                                "type": "text",
                                "text": err_msg
                            }]
                        }
                    }),
                }
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Method not found: {method}") }
            }),
        };

        writeln!(out, "{response}")?;
        out.flush()?;
    }

    Ok(())
}

fn dispatch_tool(engine: &TakhrijEngine, name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "takhrij_verify" => {
            let text = args
                .get("text")
                .and_then(Value::as_str)
                .ok_or_else(|| "Missing required string parameter `text`".to_string())?;
            let report = engine.verify(text);
            Ok(serde_json::to_value(report).map_err(|e| e.to_string())?)
        }
        "takhrij_lookup_quran" => {
            let surah = args
                .get("surah")
                .and_then(Value::as_u64)
                .ok_or_else(|| "Missing integer parameter `surah`".to_string())?
                as u16;
            let ayah = args
                .get("ayah")
                .and_then(Value::as_u64)
                .ok_or_else(|| "Missing integer parameter `ayah`".to_string())?
                as u16;
            let verse = engine
                .lookup_quran(surah, ayah)
                .ok_or_else(|| format!("Verse {surah}:{ayah} not found (out of bounds)"))?;
            let meta = engine.lookup_surah(&surah.to_string());
            Ok(json!({
                "verse": verse,
                "surah_meta": meta,
                "source": "Tanzil Project (tanzil.net) — CC BY 3.0 verbatim"
            }))
        }
        "takhrij_lookup_hadith" => {
            let collection = args
                .get("collection")
                .and_then(Value::as_str)
                .ok_or_else(|| "Missing string parameter `collection`".to_string())?;
            let number = args
                .get("number")
                .and_then(Value::as_u64)
                .ok_or_else(|| "Missing integer parameter `number`".to_string())?
                as u32;
            let hadith = engine.lookup_hadith(collection, number).ok_or_else(|| {
                format!(
                    "Hadith {collection} #{number} not found in offline Sahihayn/Nawawi40 index"
                )
            })?;
            Ok(serde_json::to_value(hadith).map_err(|e| e.to_string())?)
        }
        "takhrij_search_dua" => {
            let query = args.get("query").and_then(Value::as_str).unwrap_or("");
            let matches = engine.search_mathur(query);
            Ok(json!({
                "count": matches.len(),
                "duas": matches.into_iter().take(10).collect::<Vec<_>>()
            }))
        }
        "takhrij_get_advisory" => {
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| "Missing string parameter `id`".to_string())?;
            let adv = engine
                .get_advisory(id)
                .ok_or_else(|| format!("Advisory '{id}' not found"))?;
            Ok(serde_json::to_value(adv).map_err(|e| e.to_string())?)
        }
        "takhrij_stats" => Ok(serde_json::to_value(engine.stats()).map_err(|e| e.to_string())?),
        other => Err(format!("Unknown MCP tool: {other}")),
    }
}
