#!/usr/bin/env python3
"""Runnable stdlib-only Python guardrail demonstrating takhrij CLI gates and MCP 2025-11-25 stdio calls.

Usage (from repo root):
  python3 examples/python_guardrail.py
  TAKHRIJ_BIN=/path/to/takhrij python3 examples/python_guardrail.py
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path


def resolve_binary() -> str:
    env_bin = os.environ.get("TAKHRIJ_BIN")
    if env_bin:
        return env_bin
    repo_root = Path(__file__).resolve().parent.parent
    local_release = repo_root / "target" / "release" / "takhrij"
    if local_release.is_file():
        return str(local_release)
    found = shutil.which("takhrij")
    if found:
        return found
    raise FileNotFoundError(
        "Could not locate takhrij binary. Build with `cargo build --release --locked -p takhrij-cli` or set TAKHRIJ_BIN."
    )


def run_cli_gate(binary: str) -> None:
    bad_text = "Sahih al-Bukhari 7842: الله لا اله الا هو العزيز الحكيم"
    bad_proc = subprocess.run(
        [binary, "check", "--require-verified", "--json", "--text", bad_text],
        capture_output=True,
        text=True,
        check=False,
    )
    assert bad_proc.returncode == 1, f"expected exit 1 on hallucinated quote, got {bad_proc.returncode}"
    bad_report = json.loads(bad_proc.stdout)
    assert bad_report["verdict"] == "flagged", bad_report

    good_text = "Quran 112:1: قُلْ هُوَ ٱللَّهُ أَحَدٌ"
    good_proc = subprocess.run(
        [binary, "check", "--require-verified", "--json", "--text", good_text],
        capture_output=True,
        text=True,
        check=False,
    )
    assert good_proc.returncode == 0, f"expected exit 0 on verified quote, got {good_proc.returncode}: {good_proc.stderr}"
    good_report = json.loads(good_proc.stdout)
    assert good_report["verdict"] == "verified", good_report


def mcp_call(proc: subprocess.Popen[str], req_id: int, method: str, params: dict) -> dict:
    assert proc.stdin is not None and proc.stdout is not None
    payload = {"jsonrpc": "2.0", "id": req_id, "method": method, "params": params}
    proc.stdin.write(json.dumps(payload, ensure_ascii=False) + "\n")
    proc.stdin.flush()
    while True:
        line = proc.stdout.readline()
        if not line:
            stderr = proc.stderr.read() if proc.stderr else ""
            raise RuntimeError(f"MCP server terminated unexpectedly while awaiting id={req_id}: {stderr}")
        msg = json.loads(line)
        if msg.get("id") == req_id:
            if "error" in msg:
                raise RuntimeError(f"MCP error for {method}: {msg['error']}")
            return msg["result"]


def extract_tool_payload(result: dict) -> dict:
    if "structuredContent" in result and result["structuredContent"] is not None:
        return result["structuredContent"]
    return json.loads(result["content"][0]["text"])


def run_mcp_session(binary: str) -> tuple[str, str]:
    proc = subprocess.Popen(
        [binary, "mcp"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
    )
    try:
        assert proc.stdin is not None
        init_res = mcp_call(
            proc,
            1,
            "initialize",
            {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "takhrij-python-example", "version": "1.0.0"},
            },
        )
        assert init_res["protocolVersion"] == "2025-11-25", init_res

        proc.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
        proc.stdin.flush()

        verify_res = extract_tool_payload(
            mcp_call(
                proc,
                2,
                "tools/call",
                {
                    "name": "takhrij_verify",
                    "arguments": {"text": "Quran 2:255: قُلْ هُوَ ٱللَّهُ أَحَدٌ"},
                },
            )
        )
        assert verify_res["verdict"] == "flagged", verify_res

        ask_res = extract_tool_payload(
            mcp_call(
                proc,
                3,
                "tools/call",
                {
                    "name": "takhrij_ask_v2",
                    "arguments": {
                        "schema_version": 2,
                        "question": "Surah Al-Baqarah 2:183",
                        "input_locale": "en",
                        "output_locale": "en",
                        "previous_topic": None,
                    },
                },
            )
        )
        assert ask_res["status"] == "answered" and ask_res["mode"] == "reference", ask_res
        return verify_res["verdict"], ask_res["mode"]
    finally:
        if proc.stdin:
            proc.stdin.close()
        proc.wait(timeout=5)


def main() -> int:
    binary = resolve_binary()
    run_cli_gate(binary)
    verdict, v2_mode = run_mcp_session(binary)
    print(f"PYTHON_GUARDRAIL_OK cli_gate=ok mcp_verify={verdict} mcp_ask_v2={v2_mode}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
