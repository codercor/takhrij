use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_takhrij"))
}

#[test]
fn cli_positional_file_guard_and_conflicting_flags() {
    // Passing an existing file path as positional arg MUST exit 2 with actionable hint
    let out = bin()
        .args(["check", "Cargo.toml"])
        .output()
        .expect("run takhrij");
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--file"), "stderr: {stderr}");

    // Existing file path WITH SPACES must also exit 2
    let tmp_dir = std::env::temp_dir().join("takhrij_cli_test_spaces");
    let _ = fs::create_dir_all(&tmp_dir);
    let spaced_file = tmp_dir.join("my doc.md");
    fs::write(&spaced_file, "Quran 2:295").unwrap();
    let out_sp = bin()
        .args(["check", spaced_file.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(out_sp.status.code(), Some(2));

    // Explicit --file scans the file and flags Quran 2:295 with exit 1 on --fail-on-error
    let out_f = bin()
        .args([
            "check",
            "--file",
            spaced_file.to_str().unwrap(),
            "--fail-on-error",
        ])
        .output()
        .unwrap();
    assert_eq!(out_f.status.code(), Some(1));

    // Explicit --text forces literal interpretation even for an existing filename
    let out_t = bin()
        .args(["check", "--text", "Cargo.toml", "--json"])
        .output()
        .unwrap();
    assert_eq!(out_t.status.code(), Some(0));

    // Conflicting --file and --text must exit 2
    let out_c = bin()
        .args(["check", "--file", "Cargo.toml", "--text", "hi"])
        .output()
        .unwrap();
    assert_eq!(out_c.status.code(), Some(2));

    // --sarif without explicit input mode must exit 2 (never silently scan "missing.md" as text!)
    let out_s = bin()
        .args(["check", "--sarif", "nonexistent_doc.md"])
        .output()
        .unwrap();
    assert_eq!(out_s.status.code(), Some(2));

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn cli_sarif_2_1_0_schema_fields_and_uri_sanitization() {
    let tmp_dir = std::env::temp_dir().join("takhrij_sarif_test");
    let _ = fs::create_dir_all(&tmp_dir);
    let f = tmp_dir.join("sample doc.md");
    fs::write(&f, "Sahih al-Bukhari 7842\nQuran 2:295\n").unwrap();

    let out = bin()
        .args([
            "check",
            "--sarif",
            "--lang",
            "tr",
            "--file",
            f.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let sarif: Value = serde_json::from_slice(&out.stdout).expect("valid JSON");

    assert_eq!(sarif["version"], "2.1.0");
    let run = &sarif["runs"][0];
    assert_eq!(run["columnKind"], "unicodeCodePoints");
    let rules = run["tool"]["driver"]["rules"].as_array().unwrap();
    assert!(rules.len() >= 2, "expected driver.rules populated");

    let results = run["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    for r in results {
        let uri = r["locations"][0]["physicalLocation"]["artifactLocation"]["uri"]
            .as_str()
            .unwrap();
        assert!(!uri.contains(' '), "URI must percent-encode spaces: {uri}");
        assert!(!uri.contains('<'), "URI must not contain '<': {uri}");
        let reg = &r["locations"][0]["physicalLocation"]["region"];
        assert!(reg["startLine"].as_u64().unwrap() >= 1);
        assert!(reg["endLine"].as_u64().unwrap() >= reg["startLine"].as_u64().unwrap());
        assert!(reg["endColumn"].as_u64().unwrap() >= 1);
        assert!(r["partialFingerprints"]["primaryLocationLineHash"].is_string());
    }
    // Check Turkish localization of title in SARIF message
    let msg0 = results[0]["message"]["text"].as_str().unwrap();
    assert!(
        msg0.contains("İmkânsız") || msg0.contains("Sınır Dışı"),
        "expected localized Turkish title in SARIF: {msg0}"
    );

    // Inline --text SARIF must use valid URI "inline-input.txt" (not "<input>")
    let out_inline = bin()
        .args(["check", "--sarif", "--text", "Quran 2:295"])
        .output()
        .unwrap();
    assert_eq!(out_inline.status.code(), Some(0));
    let s_inline: Value = serde_json::from_slice(&out_inline.stdout).unwrap();
    assert_eq!(
        s_inline["runs"][0]["results"][0]["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
        "inline-input.txt"
    );

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn cli_lookup_edition_contract_and_empty_advisory_dir_fails() {
    // muslim:2699 returns 2 variants (2699.01, 2699.02)
    let out_m = bin()
        .args(["lookup", "muslim:2699", "--json"])
        .output()
        .unwrap();
    assert_eq!(out_m.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out_m.stdout).unwrap();
    assert_eq!(v["count"], 2);
    assert_eq!(v["records"][0]["arabic_number"], "2699.01");
    assert_eq!(v["records"][0]["hadith_number"], "6853");

    // muslim:seq:6853 returns exact record
    let out_seq = bin()
        .args(["lookup", "muslim:seq:6853", "--json"])
        .output()
        .unwrap();
    assert_eq!(out_seq.status.code(), Some(0));
    let vs: Value = serde_json::from_slice(&out_seq.stdout).unwrap();
    assert_eq!(vs["arabic_number"], "2699.01");

    // malformed 3-part ref exits 2
    let out_bad = bin().args(["lookup", "bukhari:1:2"]).output().unwrap();
    assert_eq!(out_bad.status.code(), Some(2));

    // Empty advisory dir exits 2
    let empty_dir = std::env::temp_dir().join("takhrij_empty_adv_dir");
    let _ = fs::create_dir_all(&empty_dir);
    let out_adv = bin()
        .args(["advisory", "validate", empty_dir.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(out_adv.status.code(), Some(2));
    let _ = fs::remove_dir_all(&empty_dir);
}

#[test]
fn mcp_stdio_protocol_conformance_and_checked_integers() {
    let mut child = bin()
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn takhrij mcp");

    let requests = [
        // 1. Initialize negotiating 2025-11-25
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
        // 2. Notification (must produce NO response!)
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        // 3. Invalid request (missing jsonrpc 2.0) -> -32600
        json!({"id":2,"method":"ping"}),
        // 4. tools/list -> check annotations
        json!({"jsonrpc":"2.0","id":3,"method":"tools/list"}),
        // 5. Unknown tool -> JSON-RPC -32602 (NOT isError)
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"does_not_exist","arguments":{}}}),
        // 6. Integer overflow surah=65537 -> must NOT wrap to 1! Must return isError: true
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"takhrij_lookup_quran","arguments":{"surah":65537,"ayah":1}}}),
        // 7. Missing required `query` in takhrij_search_dua -> isError: true
        json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"takhrij_search_dua","arguments":{}}}),
        // 8. Muslim 2699 lookup -> 2 variants
        json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"takhrij_lookup_hadith","arguments":{"collection":"muslim","number":"2699"}}}),
    ];

    {
        let stdin = child.stdin.as_mut().unwrap();
        for req in &requests {
            writeln!(stdin, "{req}").unwrap();
        }
    }

    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<Value> = stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("valid JSON-RPC line"))
        .collect();

    // 8 messages sent, 1 notification -> exactly 7 responses!
    assert_eq!(
        lines.len(),
        7,
        "Expected 7 responses, got {}: {:?}",
        lines.len(),
        lines
    );

    assert_eq!(lines[0]["id"], 1);
    assert_eq!(lines[0]["result"]["protocolVersion"], "2025-11-25");

    assert_eq!(lines[1]["id"], 2);
    assert_eq!(lines[1]["error"]["code"], -32600);

    assert_eq!(lines[2]["id"], 3);
    let tools = lines[2]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 6);
    for t in tools {
        assert_eq!(t["annotations"]["readOnlyHint"], true);
        assert_eq!(t["annotations"]["idempotentHint"], true);
        assert_eq!(t["annotations"]["openWorldHint"], false);
    }

    assert_eq!(lines[3]["id"], 4);
    assert_eq!(lines[3]["error"]["code"], -32602);

    assert_eq!(lines[4]["id"], 5);
    assert_eq!(lines[4]["result"]["isError"], true);

    assert_eq!(lines[5]["id"], 6);
    assert_eq!(lines[5]["result"]["isError"], true);

    assert_eq!(lines[6]["id"], 7);
    assert!(lines[6]["result"].get("isError").is_none());
    let payload: Value =
        serde_json::from_str(lines[6]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(payload["count"], 2);
}
