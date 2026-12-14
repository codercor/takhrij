//! Standards-compliant JSON-RPC 2.0 Model Context Protocol (MCP) stdio server.
//! Supports protocol version negotiation (2025-11-25, 2025-03-26, 2024-11-05),
//! read-only tool annotations, strict JSON-RPC validation, and checked numeric parsing.

use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use takhrij_core::TakhrijEngine;
use takhrij_core::questions::AnswerReport;
use takhrij_core::types::HadithNumberScheme;

const SUPPORTED_VERSIONS: &[&str] = &["2025-11-25", "2025-03-26", "2024-11-05"];
const LATEST_VERSION: &str = "2025-11-25";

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

        if let Some(response) = handle_mcp_request(engine, &req, trimmed) {
            writeln!(out, "{response}")?;
            out.flush()?;
        }
    }

    Ok(())
}

// A generic Value keeps only the last instance of a repeated JSON key.
// Parse the original replay envelope as a struct too, so a valid answer
// cannot conceal duplicate fields at the argument, claim or evidence level.
fn well_formed_replay(raw: &str) -> bool {
    #[derive(serde::Deserialize)]
    struct Call {
        #[serde(rename = "params")]
        _params: Params,
    }
    #[derive(serde::Deserialize)]
    struct Params {
        #[serde(rename = "arguments")]
        _arguments: Arguments,
    }
    #[derive(serde::Deserialize)]
    struct Arguments {
        #[serde(rename = "question")]
        _question: String,
        #[serde(rename = "previous_topic")]
        _previous_topic: Option<String>,
        #[serde(rename = "report")]
        _report: AnswerReport,
    }
    serde_json::from_str::<Call>(raw).is_ok()
}

/// Processes a single JSON-RPC 2.0 MCP message. Returns `None` for notifications (no `id`).
fn handle_mcp_request(engine: &TakhrijEngine, req: &Value, raw: &str) -> Option<Value> {
    let Some(obj) = req.as_object() else {
        return Some(json!({
            "jsonrpc": "2.0",
            "id": Value::Null,
            "error": { "code": -32600, "message": "Invalid Request: expected JSON object" }
        }));
    };

    let id = obj.get("id").cloned();
    let is_jsonrpc_2 = obj.get("jsonrpc").and_then(Value::as_str) == Some("2.0");
    let method_opt = obj.get("method").and_then(Value::as_str);

    if !is_jsonrpc_2 || method_opt.is_none() {
        return Some(json!({
            "jsonrpc": "2.0",
            "id": id.unwrap_or(Value::Null),
            "error": { "code": -32600, "message": "Invalid Request: missing \"jsonrpc\": \"2.0\" or string \"method\"" }
        }));
    }

    let method = method_opt.unwrap();

    // JSON-RPC notifications (no `id`) MUST NOT receive a response
    let id = id?;

    let response = match method {
        "initialize" => {
            let requested = obj
                .get("params")
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Value::as_str);
            let negotiated = requested
                .filter(|v| SUPPORTED_VERSIONS.contains(v))
                .unwrap_or(LATEST_VERSION);
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": negotiated,
                    "capabilities": {
                        "tools": {}
                    },
                    "serverInfo": {
                        "name": "takhrij",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            })
        }
        "ping" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        }),
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "tools": tool_definitions()
            }
        }),
        "tools/call" => {
            let Some(params) = obj.get("params").and_then(Value::as_object) else {
                return Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32602, "message": "Invalid params: expected object" }
                }));
            };
            let Some(tool_name) = params.get("name").and_then(Value::as_str) else {
                return Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32602, "message": "Invalid params: missing string `name`" }
                }));
            };
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            if !args.is_object() {
                return Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32602, "message": "Invalid params: `arguments` must be an object" }
                }));
            }
            let result = if tool_name == "takhrij_verify_answer" && !well_formed_replay(raw) {
                ToolDispatch::ToolError(
                    "Expected a valid replay request with unique report fields".into(),
                )
            } else {
                dispatch_tool(engine, tool_name, &args)
            };
            match result {
                ToolDispatch::Ok(payload) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{
                            "type": "text",
                            "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
                        }]
                    }
                }),
                ToolDispatch::ToolError(err_msg) => json!({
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
                ToolDispatch::UnknownTool(unknown) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {
                        "code": -32602,
                        "message": format!("Unknown tool: {unknown}")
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

    Some(response)
}

enum ToolDispatch {
    Ok(Value),
    ToolError(String),
    UnknownTool(String),
}

fn tool_definitions() -> Value {
    let ro = json!({
        "readOnlyHint": true,
        "destructiveHint": false,
        "idempotentHint": true,
        "openWorldHint": false
    });
    let question = json!({
        "type": "string",
        "minLength": 1,
        "description": "Turkish question, e.g. Gıybet haram mı?"
    });
    let previous_topic = json!({
        "type": "string",
        "minLength": 1,
        "description": "For a follow-up use the topic_id returned by the preceding answer. Omit for an independent question."
    });
    json!([
        {
            "name": "takhrij_verify",
            "description": "Offline deterministic linter for Quranic verses, 14,982 classical Arabic hadiths (Bukhari, Muslim, Nawawi 40), Ma'thur duas, citation bounds, and Open Mawdu'at advisories.",
            "annotations": ro,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": {
                        "type": "string",
                        "description": "Text to verify or lint (Arabic, Turkish, English, transliteration, or LLM Markdown)."
                    }
                },
                "required": ["text"]
            }
        },
        {
            "name": "takhrij_ask",
            "description": "Answer a Turkish question from offline sources. Each grounded claim has a zero-based evidence_index and a verbatim anchor. Passage search returns text matches only. An abstained status means no supported answer. No conversation state is saved.",
            "annotations": ro,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "question": question,
                    "previous_topic": previous_topic
                },
                "required": ["question"]
            }
        },
        {
            "name": "takhrij_verify_answer",
            "description": "Replay a Turkish question with its original context and compare the entire report, claims and sources. Returns valid only for a matching answered report. This checks reproducibility, not scholarly interpretation.",
            "annotations": ro,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "question": question,
                    "previous_topic": previous_topic,
                    "report": {
                        "type": "object",
                        "description": "Complete parsed JSON result of takhrij_ask including null fields."
                    }
                },
                "required": ["question", "report"]
            }
        },
        {
            "name": "takhrij_lookup_quran",
            "description": "Look up a verbatim Tanzil Uthmani Quran verse by surah (1-114) and ayah number, returning Arabic text plus English (Pickthall) and Turkish (Elmalili) translations.",
            "annotations": ro,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "surah": { "type": "integer", "minimum": 1, "maximum": 114 },
                    "ayah": { "type": "integer", "minimum": 1, "maximum": 286 }
                },
                "required": ["surah", "ayah"]
            }
        },
        {
            "name": "takhrij_lookup_hadith",
            "description": "Look up lossless classical Arabic hadith record(s) offline from Sahih al-Bukhari ('bukhari'), Sahih Muslim ('muslim'), or Forty Hadith of al-Nawawi ('nawawi40'). For Muslim, defaults to Arabic edition numbering ('2699' returns 2699.01 & 2699.02); pass scheme='sequential' for sequential IDs (e.g. 6853).",
            "annotations": ro,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "collection": {
                        "type": "string",
                        "description": "Collection ID or alias: bukhari, muslim, or nawawi40"
                    },
                    "number": {
                        "description": "Hadith identifier as string or integer (e.g. '2699', '2699.01', 6306)."
                    },
                    "scheme": {
                        "type": "string",
                        "enum": ["default", "arabic", "sequential"],
                        "description": "Optional numbering scheme (default: arabic for muslim, sequential for bukhari/nawawi40)."
                    }
                },
                "required": ["collection", "number"]
            }
        },
        {
            "name": "takhrij_search_dua",
            "description": "Search canonical Ma'thur duas (Quranic Rabbana & prophetic supplications) by occasion, title, meaning, or phonetic Latin transliteration.",
            "annotations": ro,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "Topic, occasion (e.g. 'anxiety', 'debt', 'morning'), title, meaning, or transliteration."
                    }
                },
                "required": ["query"]
            }
        },
        {
            "name": "takhrij_get_advisory",
            "description": "Retrieve full scholarly details, citations, and authentic alternatives for a CVE-style Open Mawdu'at advisory ID (e.g. MWD-2026-0006).",
            "annotations": ro,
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
            "description": "Return statistics about the embedded Quran, hadith, Ma'thur dua, and Open Mawdu'at advisory corpus.",
            "annotations": ro,
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        }
    ])
}

fn dispatch_tool(engine: &TakhrijEngine, name: &str, args: &Value) -> ToolDispatch {
    match name {
        "takhrij_verify" => {
            let Some(text) = args.get("text").and_then(Value::as_str) else {
                return ToolDispatch::ToolError("Missing required string parameter `text`".into());
            };
            let report = engine.verify(text);
            match serde_json::to_value(report) {
                Ok(v) => ToolDispatch::Ok(v),
                Err(e) => ToolDispatch::ToolError(e.to_string()),
            }
        }
        "takhrij_ask" | "takhrij_verify_answer" => {
            let Some(question) = args
                .get("question")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            else {
                return ToolDispatch::ToolError(
                    "Expected a nonempty string parameter `question`".into(),
                );
            };
            let previous = match args.get("previous_topic") {
                None => None,
                Some(Value::String(id)) if !id.trim().is_empty() => Some(id.trim()),
                Some(_) => {
                    return ToolDispatch::ToolError(
                        "Expected a nonempty string parameter `previous_topic`".into(),
                    );
                }
            };
            if name == "takhrij_verify_answer" {
                let Some(report) = args.get("report").and_then(AnswerReport::from_wire) else {
                    return ToolDispatch::ToolError(
                        "Expected a complete takhrij_ask JSON object for `report`".into(),
                    );
                };
                let valid = engine.verify_answer(question, previous, &report);
                return ToolDispatch::Ok(json!({ "valid": valid }));
            }
            let report = match previous {
                Some(id) => engine.ask_followup(question, id),
                None => engine.ask(question),
            };
            match serde_json::to_value(report) {
                Ok(v) => ToolDispatch::Ok(v),
                Err(e) => ToolDispatch::ToolError(e.to_string()),
            }
        }
        "takhrij_lookup_quran" => {
            let Some(surah_u64) = args.get("surah").and_then(Value::as_u64) else {
                return ToolDispatch::ToolError(
                    "Missing non-negative integer parameter `surah`".into(),
                );
            };
            let Some(ayah_u64) = args.get("ayah").and_then(Value::as_u64) else {
                return ToolDispatch::ToolError(
                    "Missing non-negative integer parameter `ayah`".into(),
                );
            };
            let Ok(surah) = u16::try_from(surah_u64) else {
                return ToolDispatch::ToolError(format!(
                    "Surah {surah_u64} is out of bounds (valid range: 1..=114)"
                ));
            };
            let Ok(ayah) = u16::try_from(ayah_u64) else {
                return ToolDispatch::ToolError(format!("Ayah {ayah_u64} is out of bounds"));
            };
            let Some(verse) = engine.lookup_quran(surah, ayah) else {
                return ToolDispatch::ToolError(format!(
                    "Verse {surah}:{ayah} not found (out of bounds)"
                ));
            };
            let meta = engine.lookup_surah(&surah.to_string());
            ToolDispatch::Ok(json!({
                "verse": verse,
                "surah_meta": meta,
                "source": "Tanzil Project (tanzil.net) — CC BY 3.0 verbatim"
            }))
        }
        "takhrij_lookup_hadith" => {
            let Some(collection) = args.get("collection").and_then(Value::as_str) else {
                return ToolDispatch::ToolError("Missing string parameter `collection`".into());
            };
            let num_str: String = match args.get("number") {
                Some(Value::String(s)) if !s.trim().is_empty() => s.trim().to_string(),
                Some(Value::Number(n)) => {
                    if let Some(u) = n.as_u64() {
                        match u32::try_from(u) {
                            Ok(valid) => valid.to_string(),
                            Err(_) => {
                                return ToolDispatch::ToolError(format!(
                                    "Hadith number {u} exceeds supported integer range"
                                ));
                            }
                        }
                    } else {
                        return ToolDispatch::ToolError(
                            "Parameter `number` must be a non-negative integer or string identifier"
                                .into(),
                        );
                    }
                }
                _ => {
                    return ToolDispatch::ToolError(
                        "Missing required parameter `number` (integer or string)".into(),
                    );
                }
            };
            let scheme = match args.get("scheme").and_then(Value::as_str) {
                None | Some("default") => HadithNumberScheme::Default,
                Some("arabic") => HadithNumberScheme::Arabic,
                Some("sequential") => HadithNumberScheme::Sequential,
                Some(other) => {
                    return ToolDispatch::ToolError(format!(
                        "Invalid `scheme` '{other}'; expected 'default', 'arabic', or 'sequential'"
                    ));
                }
            };
            let records = engine.lookup_hadith_records(collection, &num_str, scheme);
            if records.is_empty() {
                return ToolDispatch::ToolError(format!(
                    "Hadith {collection} #{num_str} not found under {:?} numbering in offline Bukhari/Muslim/Nawawi40 index",
                    scheme
                ));
            }
            ToolDispatch::Ok(json!({
                "count": records.len(),
                "collection": records[0].collection,
                "hadith_number": records[0].hadith_number,
                "arabic_number": records[0].arabic_number,
                "text_ar": records[0].text_ar,
                "records": records,
                "source": "fawazahmed0/hadith-api@1 (Classical Arabic, public domain / Unlicense)"
            }))
        }
        "takhrij_search_dua" => {
            let Some(query) = args.get("query").and_then(Value::as_str) else {
                return ToolDispatch::ToolError("Missing required string parameter `query`".into());
            };
            let matches = engine.search_mathur(query);
            ToolDispatch::Ok(json!({
                "count": matches.len(),
                "duas": matches.into_iter().take(10).collect::<Vec<_>>()
            }))
        }
        "takhrij_get_advisory" => {
            let Some(id) = args.get("id").and_then(Value::as_str) else {
                return ToolDispatch::ToolError("Missing required string parameter `id`".into());
            };
            let Some(adv) = engine.get_advisory(id) else {
                return ToolDispatch::ToolError(format!("Advisory '{id}' not found"));
            };
            match serde_json::to_value(adv) {
                Ok(v) => ToolDispatch::Ok(v),
                Err(e) => ToolDispatch::ToolError(e.to_string()),
            }
        }
        "takhrij_stats" => match serde_json::to_value(engine.stats()) {
            Ok(v) => ToolDispatch::Ok(v),
            Err(e) => ToolDispatch::ToolError(e.to_string()),
        },
        other => ToolDispatch::UnknownTool(other.to_string()),
    }
}
