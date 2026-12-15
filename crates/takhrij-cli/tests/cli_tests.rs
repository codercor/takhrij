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
fn cli_ask_returns_evidence_or_abstains() {
    let question = "Gıybet haram mı?";
    let run = bin().args(["ask", question, "--json"]).output().unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let report: Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(report["status"], "answered");
    let evidence = report["evidence"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["locator"]["quran"] == json!([49, 12]))
        .expect("A direct verse for gıybet");

    let plain = bin().args(["ask", question]).output().unwrap();
    assert!(plain.status.success());
    let text = String::from_utf8(plain.stdout).unwrap();
    for (index, item) in report["evidence"].as_array().unwrap().iter().enumerate() {
        let label = format!("[{}] {}", index + 1, item["reference"].as_str().unwrap());
        assert!(text.contains(&label));
    }
    assert_eq!(
        text.matches(report["answer_tr"].as_str().unwrap()).count(),
        1
    );
    for field in [
        &report["answer_tr"],
        &evidence["reference"],
        &evidence["arabic"],
        &evidence["translation_tr"],
        &evidence["source"],
    ] {
        let part = field.as_str().unwrap();
        assert!(!part.is_empty() && text.contains(part));
    }

    let unsupported = bin()
        .args(["ask", "Özel durumumda ne yapmalıyım?", "--json"])
        .output()
        .unwrap();
    assert!(unsupported.status.success());
    let report: Value = serde_json::from_slice(&unsupported.stdout).unwrap();
    assert_eq!(report["status"], "abstained");
    assert_eq!(report["mode"], "abstained");
    assert_eq!(report["evidence"], json!([]));
    assert_eq!(report["claims"], json!([]));
    assert!(report["reason"].is_string());
    let abstained = verify_stdin(&["Özel durumumda ne yapmalıyım?"], &unsupported.stdout);
    assert_eq!(abstained.status.code(), Some(1));

    let blank = bin().args(["ask", "   "]).output().unwrap();
    assert_eq!(blank.status.code(), Some(2));
}

fn mcp_responses(requests: &[impl std::fmt::Display]) -> Vec<Value> {
    let mut child = bin()
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn takhrij mcp");

    {
        let stdin = child.stdin.as_mut().unwrap();
        for req in requests {
            writeln!(stdin, "{req}").unwrap();
        }
    }

    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("valid JSON-RPC line"))
        .collect()
}

#[test]
fn cli_and_mcp_agree_on_followups_without_persisting_context() {
    let first = "Kardeşlik ile ilgili delil var mı?";
    let next = "Peki bununla ilgili hadis var mı?";
    let output = bin().args(["ask", first, "--json"]).output().unwrap();
    assert!(output.status.success());
    let first_report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let topic = first_report["topic_id"].as_str().unwrap();
    assert_eq!(topic, "kardeslik");

    let followup = bin()
        .args(["ask", next, "--topic", topic, "--json"])
        .output()
        .unwrap();
    assert!(followup.status.success());
    let report: Value = serde_json::from_slice(&followup.stdout).unwrap();
    assert_eq!(report["status"], "answered");
    assert_eq!(report["mode"], "grounded_answer");
    assert_eq!(report["topic_id"], topic);
    assert_eq!(report["evidence"].as_array().unwrap().len(), 1);
    let hadith = &report["evidence"][0];
    assert_eq!(hadith["locator"]["hadith"], json!(["bukhari", "13"]));
    let claims = report["claims"].as_array().unwrap();
    assert!(!claims.is_empty());
    for claim in claims {
        assert_eq!(claim["evidence_index"], 0);
        let anchor = claim["anchor"].as_str().unwrap();
        assert!(!anchor.trim().is_empty() && hadith["arabic"].as_str().unwrap().contains(anchor));
    }
    assert!(report["answer_tr"].as_str().unwrap().contains("[1]"));
    let valid = verify_stdin(&[next, "--topic", topic], &followup.stdout);
    assert_eq!(valid.status.code(), Some(0));
    let no_context = verify_stdin(&[next], &followup.stdout);
    assert_eq!(no_context.status.code(), Some(1));

    let blank = bin().args(["ask", next, "--topic", "  "]).output().unwrap();
    assert_eq!(blank.status.code(), Some(2));

    let ask = |id: i32, args: Value| {
        json!({
            "jsonrpc":"2.0","id":id,"method":"tools/call",
            "params":{"name":"takhrij_ask","arguments":args}
        })
    };
    let requests = [
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        ask(1, json!({"question":first})),
        ask(2, json!({"question":next, "previous_topic":topic})),
        ask(3, json!({"question":next})),
        ask(4, json!({"question":next, "previous_topic":"  "})),
        ask(5, json!({"question":next, "previous_topic":3})),
        ask(6, json!({"question":next, "previous_topic":null})),
        json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"takhrij_verify_answer","arguments":{"question":next, "previous_topic":topic, "report":report}}}),
    ];
    let lines = mcp_responses(&requests);
    assert_eq!(lines.len(), 8);
    let payload = |i: usize| -> Value {
        serde_json::from_str(lines[i]["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    assert_eq!(payload(1), first_report);
    assert_eq!(payload(2), report);
    assert_eq!(payload(3)["status"], "abstained");
    assert_eq!(payload(7), json!({"valid":true}));
    for line in &lines[4..7] {
        assert_eq!(line["result"]["isError"], true);
    }
}

fn verify_stdin(args: &[&str], bytes: &[u8]) -> std::process::Output {
    let mut child = bin()
        .arg("verify-answer")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn verify_answer_replays_and_fails_closed_for_tampered_or_incomplete_input() {
    let question = "İhlâs 112:1";
    let answer = bin().args(["ask", question, "--json"]).output().unwrap();
    assert!(answer.status.success());
    let report: Value = serde_json::from_slice(&answer.stdout).unwrap();
    assert_eq!(report["mode"], "reference");

    let valid = verify_stdin(&[question, "-"], &answer.stdout);
    assert_eq!(
        valid.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&valid.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&valid.stdout).unwrap(),
        json!({"valid":true})
    );

    let mut altered = report.clone();
    altered["evidence"][0]["arabic"] = json!("altered");
    let path = std::env::temp_dir().join(format!("takhrij-replay-{}.json", std::process::id()));
    fs::write(&path, altered.to_string()).unwrap();
    let invalid = bin()
        .args(["verify-answer", question, "--file"])
        .arg(&path)
        .output()
        .unwrap();
    fs::remove_file(&path).unwrap();
    assert_eq!(invalid.status.code(), Some(1));
    assert_eq!(
        serde_json::from_slice::<Value>(&invalid.stdout).unwrap(),
        json!({"valid":false})
    );

    let mut incomplete = report.clone();
    incomplete.as_object_mut().unwrap().remove("reason");
    let mut extra = report.clone();
    extra["evidence"][0]["extra"] = json!("untrusted");
    let repeated = format!(r#"{{"status":"answered",{}"#, &report.to_string()[1..]);
    for malformed in [
        "not json",
        &incomplete.to_string(),
        &extra.to_string(),
        &repeated,
    ] {
        let output = verify_stdin(&[question], malformed.as_bytes());
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
    }

    let check = |id: usize, data: &Value| {
        json!({
            "jsonrpc":"2.0","id":id,"method":"tools/call",
            "params":{"name":"takhrij_verify_answer","arguments":{"question":question, "report":data}}
        })
    };
    let original = check(1, &report).to_string();
    let duplicate = original.replacen(r#""answer_tr":"#, r#""answer_tr":"forged","answer_tr":"#, 1);
    assert_ne!(original, duplicate);
    let lines = mcp_responses(&[
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}).to_string(),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}).to_string(),
        check(1, &report).to_string(),
        check(2, &altered).to_string(),
        check(3, &incomplete).to_string(),
        check(4, &extra).to_string(),
        check(5, &Value::Null).to_string(),
        duplicate,
    ]);
    assert_eq!(lines.len(), 7);
    for (index, valid) in [(1, true), (2, false)] {
        let result: Value = serde_json::from_str(
            lines[index]["result"]["content"][0]["text"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(result, json!({"valid":valid}));
    }
    assert!(
        lines[3..]
            .iter()
            .all(|line| line["result"]["isError"] == true)
    );
}

#[test]
fn mcp_stdio_protocol_conformance_and_checked_integers() {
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
        json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"takhrij_ask","arguments":{"question":"Gıybet haram mı?"}}}),
        json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"takhrij_ask","arguments":{"question":"  "}}}),
        json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"takhrij_ask","arguments":{"question":"Özel durumumda ne yapmalıyım?"}}}),
        json!({"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"takhrij_ask","arguments":{"question":"Gıybet haram mı?"}}}),
        json!({"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"takhrij_ask","arguments":{"question":49}}}),
    ];

    let lines = mcp_responses(&requests);
    // Only the initialized notification has no response.
    assert_eq!(lines.len(), requests.len() - 1);

    assert_eq!(lines[0]["id"], 1);
    assert_eq!(lines[0]["result"]["protocolVersion"], "2025-11-25");

    assert_eq!(lines[1]["id"], 2);
    assert_eq!(lines[1]["error"]["code"], -32600);

    assert_eq!(lines[2]["id"], 3);
    let tools = lines[2]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 10);
    let replay = tools
        .iter()
        .find(|tool| tool["name"] == "takhrij_verify_answer")
        .unwrap();
    assert_eq!(
        replay["inputSchema"]["required"],
        json!(["question", "report"])
    );
    assert_eq!(
        replay["inputSchema"]["properties"]["report"]["type"],
        "object"
    );
    let ask = tools
        .iter()
        .find(|tool| tool["name"] == "takhrij_ask")
        .unwrap();
    assert_eq!(ask["inputSchema"]["required"], json!(["question"]));
    assert_eq!(
        ask["inputSchema"]["properties"]["previous_topic"]["type"],
        "string"
    );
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

    for (index, status) in [(7, "answered"), (9, "abstained")] {
        let result = &lines[index]["result"];
        assert!(result.get("isError").is_none());
        let report: Value =
            serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(report["status"], status);
        assert_eq!(
            report["evidence"].as_array().unwrap().is_empty(),
            status == "abstained"
        );
    }
    assert_eq!(lines[8]["result"]["isError"], true);
    assert_eq!(lines[10]["result"], lines[7]["result"]);
    assert_eq!(lines[11]["result"]["isError"], true);
}

#[test]
fn strict_verification_requires_full_coverage_and_keeps_the_json_report() {
    for (text, exit_code, verdict) in [
        ("İhlas, 112/1: قل هو الله أحد", 0, "verified"),
        ("Bakara 112:1 قل هو الله أحد", 1, "flagged"),
        (
            "Bu kesin zenginlik getirir. قل هو الله أحد",
            1,
            "partially_verified",
        ),
        ("Kul huvallahu ehad", 1, "suggested_match"),
        ("Tanımsız metin", 1, "personal_or_unattributed"),
    ] {
        let out = bin()
            .args(["check", "--require-verified", "--json", "--text", text])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(exit_code), "{text}");
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["verdict"], verdict, "{text}");
    }
}

#[test]
fn cli_and_mcp_v2_parity_replay_tamper_and_exit_codes() {
    let tmp = std::env::temp_dir().join(format!("takhrij-v2-cli-{}", std::process::id()));
    fs::create_dir_all(&tmp).unwrap();

    // 1. Reference lookup across TR, EN, AR + exact quote search + production review_pending + personal
    let reqs = [
        (
            "ref_ar",
            json!({"schema_version":2,"question":"البقرة ٢:١٨٣","input_locale":"ar","output_locale":"ar","previous_topic":null}),
            "reference",
        ),
        (
            "ref_range_en",
            json!({"schema_version":2,"question":"Ta-Ha 20:25–28","input_locale":"en","output_locale":"en","previous_topic":null}),
            "reference",
        ),
        (
            "search_ar",
            json!({"schema_version":2,"question":"في أي آية ورد «لَآ إِكْرَاهَ فِى ٱلدِّينِ»؟","input_locale":"ar","output_locale":"tr","previous_topic":null}),
            "passage_search",
        ),
        (
            "prod_review_pending",
            json!({"schema_version":2,"question":"Gıybet haram mı?","input_locale":"tr","output_locale":"en","previous_topic":null}),
            "abstained",
        ),
        (
            "personal_tr",
            json!({"schema_version":2,"question":"Benim hastalığımla yarın oruç tutmam gerekir mi?","input_locale":"tr","output_locale":"tr","previous_topic":null}),
            "abstained",
        ),
    ];

    let mut mcp_calls = vec![
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"v2-parity","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    ];

    let mut cli_reports = Vec::new();
    for (idx, (name, req_val, expected_mode)) in reqs.iter().enumerate() {
        let req_path = tmp.join(format!("{name}.req.json"));
        let rep_path = tmp.join(format!("{name}.rep.json"));
        fs::write(&req_path, serde_json::to_string(req_val).unwrap()).unwrap();

        let out = bin()
            .args(["ask-v2", "--request"])
            .arg(&req_path)
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "{name}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let rep: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(rep["mode"], *expected_mode, "{name}");
        if *name == "prod_review_pending" {
            assert_eq!(rep["reason"], "review_pending");
        }
        fs::write(&rep_path, &out.stdout).unwrap();

        // Verify via CLI verify-answer-v2
        let ver = bin()
            .args(["verify-answer-v2", "--request"])
            .arg(&req_path)
            .args(["--file"])
            .arg(&rep_path)
            .output()
            .unwrap();
        let ver_json: Value = serde_json::from_slice(&ver.stdout).unwrap();
        if rep["status"] == "answered" {
            assert_eq!(ver.status.code(), Some(0), "{name}");
            assert_eq!(ver_json, json!({"verified":true,"code":"ok"}), "{name}");

            // Tamper test: modify answer -> exit 1 + report_mismatch
            let mut tampered = rep.clone();
            tampered["answer"] = json!("tampered");
            let tamp_path = tmp.join(format!("{name}.tampered.json"));
            fs::write(&tamp_path, serde_json::to_string(&tampered).unwrap()).unwrap();
            let tver = bin()
                .args(["verify-answer-v2", "--request"])
                .arg(&req_path)
                .args(["--file"])
                .arg(&tamp_path)
                .output()
                .unwrap();
            assert_eq!(tver.status.code(), Some(1), "{name}");
            let tjson: Value = serde_json::from_slice(&tver.stdout).unwrap();
            assert_eq!(
                tjson,
                json!({"verified":false,"code":"report_mismatch"}),
                "{name}"
            );
        } else {
            assert_eq!(ver.status.code(), Some(1), "{name}");
            assert_eq!(
                ver_json,
                json!({"verified":false,"code":"not_answered"}),
                "{name}"
            );
        }

        mcp_calls.push(json!({
            "jsonrpc":"2.0","id": (idx + 1) * 10,"method":"tools/call",
            "params":{"name":"takhrij_ask_v2","arguments": req_val}
        }));
        mcp_calls.push(json!({
            "jsonrpc":"2.0","id": (idx + 1) * 10 + 1,"method":"tools/call",
            "params":{"name":"takhrij_verify_answer_v2","arguments":{"request": req_val, "report": rep}}
        }));
        cli_reports.push(rep);
    }

    // Check CLI rejects both --request - and --file - with exit code 2
    let both_stdin = bin()
        .args(["verify-answer-v2", "--request", "-", "--file", "-"])
        .output()
        .unwrap();
    assert_eq!(both_stdin.status.code(), Some(2));

    // Check CLI rejects duplicate JSON keys with exit code 2
    let dup_path = tmp.join("dup.req.json");
    fs::write(
        &dup_path,
        r#"{"schema_version":2,"question":"Bakara 2:183","question":"Bakara 2:255","input_locale":"tr","output_locale":"tr","previous_topic":null}"#,
    )
    .unwrap();
    let dup_out = bin()
        .args(["ask-v2", "--request"])
        .arg(&dup_path)
        .output()
        .unwrap();
    assert_eq!(dup_out.status.code(), Some(2));

    // Check MCP exact byte-for-byte parity with CLI across all 5 V2 requests + verify results
    let mcp_out = mcp_responses(&mcp_calls);
    assert_eq!(mcp_out.len(), 1 + reqs.len() * 2);
    for (idx, cli_rep) in cli_reports.iter().enumerate() {
        let ask_resp = &mcp_out[1 + idx * 2];
        assert!(ask_resp["result"].get("isError").is_none());
        let mcp_rep: Value =
            serde_json::from_str(ask_resp["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(&mcp_rep, cli_rep, "CLI/MCP V2 mismatch at index {idx}");

        let ver_resp = &mcp_out[1 + idx * 2 + 1];
        assert!(ver_resp["result"].get("isError").is_none());
        let mcp_ver: Value =
            serde_json::from_str(ver_resp["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        let expected_ver = if cli_rep["status"] == "answered" {
            json!({"verified":true,"code":"ok"})
        } else {
            json!({"verified":false,"code":"not_answered"})
        };
        assert_eq!(mcp_ver, expected_ver);
    }

    // Audit-2 MCP contract: V2 invalid params return JSON-RPC -32602 (NOT isError)
    // and tools/list exposes full inline report schema for takhrij_verify_answer_v2.
    let v2_err_calls = [
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"v2-err","version":"1"}}}).to_string(),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}).to_string(),
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string(),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"takhrij_ask_v2","arguments":{"schema_version":2,"question":"Bakara 2:183","input_locale":"tr","output_locale":"tr"}}}).to_string(),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"takhrij_ask_v2","arguments":{"schema_version":2,"question":"Bakara 2:183","input_locale":"de","output_locale":"tr","previous_topic":null}}}).to_string(),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"takhrij_ask_v2","arguments":{"schema_version":2,"question":46,"input_locale":"tr","output_locale":"tr","previous_topic":null}}}).to_string(),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"takhrij_ask_v2","arguments":{"schema_version":2,"question":"Bakara 2:183","input_locale":"tr","output_locale":"tr","previous_topic":"nonexistent-topic"}}}).to_string(),
        r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"takhrij_ask_v2","arguments":{"schema_version":2,"question":"Bakara 2:183","question":"Bakara 2:255","input_locale":"tr","output_locale":"tr","previous_topic":null}}}"#.to_string(),
    ];
    let v2_err_out = mcp_responses(&v2_err_calls);
    assert_eq!(v2_err_out.len(), 7);
    let ver_tool = v2_err_out[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "takhrij_verify_answer_v2")
        .unwrap();
    let rep_schema = &ver_tool["inputSchema"]["properties"]["report"];
    assert_eq!(rep_schema["additionalProperties"], false);
    assert_eq!(rep_schema["required"].as_array().unwrap().len(), 15);
    assert!(rep_schema["properties"]["evidence"]["items"]["properties"]["source_id"].is_object());
    for resp in &v2_err_out[2..] {
        assert_eq!(resp["error"]["code"], -32602, "expected -32602: {resp}");
    }

    let _ = fs::remove_dir_all(&tmp);
}
