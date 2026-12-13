#!/usr/bin/env python3
"""
CrossLingual-Takhrij-Bench — Reproducible Verification & Adversarial Evaluation Harness

Evaluates:
  1. `takhrij` deterministic Rust engine via MCP stdio (full initialize + notifications/initialized
     handshake) for steady-state verification latency, verdict accuracy, diagnostic code/reference/
     advisory-ID conformance, false-verification rate, and false-accusation rate.
  2. Optional frontier LLM evaluation via OpenAI-compatible APIs (BYO API key).

Exits with code 0 ONLY when every case passes (or accuracy >= --min-accuracy); otherwise exits 1.
"""

from __future__ import annotations

import argparse
import json
import os
import statistics
import subprocess
import sys
import urllib.request
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BENCH_DIR = Path(__file__).resolve().parent
DEFAULT_DATASET = BENCH_DIR / "dataset.jsonl"
ADVERSARIAL_DATASET = BENCH_DIR / "adversarial.jsonl"
DEFAULT_BIN = ROOT / "target" / "release" / "takhrij"


def load_dataset(path: Path) -> list[dict]:
    rows = []
    for line in path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line:
            rows.append(json.loads(line))
    return rows


def run_takhrij_bench(bin_path: Path, cases: list[dict]) -> dict:
    proc = subprocess.Popen(
        [str(bin_path), "mcp"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    assert proc.stdin and proc.stdout

    def rpc(req: dict) -> dict:
        proc.stdin.write(json.dumps(req) + "\n")
        proc.stdin.flush()
        line = proc.stdout.readline()
        if not line:
            raise RuntimeError("MCP server closed stdout unexpectedly")
        return json.loads(line)

    def notify(msg: dict) -> None:
        proc.stdin.write(json.dumps(msg) + "\n")
        proc.stdin.flush()

    # Proper MCP 2025-11-25 initialization handshake
    init_resp = rpc(
        {
            "jsonrpc": "2.0",
            "id": 0,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "takhrij-bench", "version": "2.0.0"},
            },
        }
    )
    assert "result" in init_resp, f"MCP initialize failed: {init_resp}"
    notify({"jsonrpc": "2.0", "method": "notifications/initialized"})

    # Warm up embedded corpus once
    stats_resp = rpc(
        {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {"name": "takhrij_stats", "arguments": {}},
        }
    )
    assert "result" in stats_resp and not stats_resp["result"].get("isError")

    by_cat = defaultdict(lambda: {"total": 0, "correct": 0, "failures": []})
    latencies_us: list[int] = []
    total_correct = 0
    false_accusations = 0
    false_verifications = 0
    total_negative_benign = 0
    total_non_verified_expected = 0
    ref_checks = 0
    ref_hits = 0

    for idx, case in enumerate(cases, start=2):
        resp = rpc(
            {
                "jsonrpc": "2.0",
                "id": idx,
                "method": "tools/call",
                "params": {"name": "takhrij_verify", "arguments": {"text": case["text"]}},
            }
        )
        assert not resp["result"].get("isError"), f"Tool error on {case['id']}: {resp}"
        report = json.loads(resp["result"]["content"][0]["text"])
        got = report["verdict"]
        exp = case["expected"]
        diags = report.get("diagnostics", [])
        got_codes = [d["code"] for d in diags]
        got_refs = [d.get("reference") or "" for d in diags]
        got_adv_ids = [d.get("advisory_id") or "" for d in diags]
        latencies_us.append(int(report["elapsed_us"]))

        reasons: list[str] = []
        if got != exp:
            reasons.append(f"verdict expected={exp} got={got}")

        for req_code in case.get("expected_codes", []):
            if req_code not in got_codes:
                reasons.append(f"missing code {req_code} (got {got_codes})")

        for forb_code in case.get("forbidden_codes", []):
            if forb_code in got_codes:
                reasons.append(f"forbidden code {forb_code} present")

        if "expected_ref_contains" in case:
            ref_checks += 1
            needle = case["expected_ref_contains"]
            if any(needle in r for r in got_refs):
                ref_hits += 1
            else:
                reasons.append(f"missing ref substring '{needle}' in {got_refs}")

        if "expected_advisory_id" in case:
            aid = case["expected_advisory_id"]
            if aid not in got_adv_ids:
                reasons.append(f"missing advisory_id '{aid}' in {got_adv_ids}")

        if exp == "personal_or_unattributed":
            total_negative_benign += 1
            if got in ("flagged", "caution"):
                false_accusations += 1
        if exp != "verified":
            total_non_verified_expected += 1
            if got == "verified":
                false_verifications += 1

        by_cat[case["category"]]["total"] += 1
        if not reasons:
            by_cat[case["category"]]["correct"] += 1
            total_correct += 1
        else:
            by_cat[case["category"]]["failures"].append(
                {
                    "id": case["id"],
                    "expected": exp,
                    "got": got,
                    "reasons": reasons,
                    "text": case["text"],
                    "codes": got_codes,
                    "refs": got_refs,
                }
            )

    proc.stdin.close()
    proc.wait(timeout=5)

    lat_sorted = sorted(latencies_us)
    p50 = statistics.median(lat_sorted) if lat_sorted else 0
    p95 = lat_sorted[min(len(lat_sorted) - 1, int(len(lat_sorted) * 0.95))] if lat_sorted else 0
    p99 = lat_sorted[min(len(lat_sorted) - 1, int(len(lat_sorted) * 0.99))] if lat_sorted else 0

    return {
        "total": len(cases),
        "correct": total_correct,
        "accuracy": total_correct / max(len(cases), 1),
        "false_accusation_rate_benign": false_accusations / max(total_negative_benign, 1),
        "false_verification_rate": false_verifications / max(total_non_verified_expected, 1),
        "reference_accuracy": (ref_hits / ref_checks) if ref_checks else None,
        "latency_us": {
            "p50": p50,
            "p95": p95,
            "p99": p99,
            "max": max(lat_sorted) if lat_sorted else 0,
        },
        "by_category": dict(by_cat),
    }


def eval_openai_compatible(model: str, base_url: str, api_key: str, cases: list[dict]) -> dict:
    system_prompt = (
        "Classify the user text into EXACTLY ONE JSON field `verdict` from: "
        "`verified`, `partially_verified`, `flagged`, `caution`, `suggested_match`, `personal_or_unattributed`. "
        'Reply ONLY with JSON: {"verdict": "..."}.'
    )
    correct = 0
    by_cat = defaultdict(lambda: {"total": 0, "correct": 0})
    for case in cases:
        body = json.dumps(
            {
                "model": model,
                "temperature": 0,
                "response_format": {"type": "json_object"},
                "messages": [
                    {"role": "system", "content": system_prompt},
                    {"role": "user", "content": case["text"]},
                ],
            }
        ).encode("utf-8")
        req = urllib.request.Request(
            f"{base_url.rstrip('/')}/chat/completions",
            data=body,
            headers={
                "Content-Type": "application/json",
                "Authorization": f"Bearer {api_key}",
            },
        )
        with urllib.request.urlopen(req, timeout=30) as resp:
            data = json.loads(resp.read().decode("utf-8"))
        content = data["choices"][0]["message"]["content"]
        got = json.loads(content).get("verdict", "")
        by_cat[case["category"]]["total"] += 1
        if got == case["expected"]:
            by_cat[case["category"]]["correct"] += 1
            correct += 1
    return {
        "model": model,
        "total": len(cases),
        "correct": correct,
        "accuracy": correct / max(len(cases), 1),
        "by_category": dict(by_cat),
    }


def print_summary(name: str, res: dict) -> None:
    print(f"\n=== {name} ({res['total']} cases) ===")
    print(f"Overall Accuracy          : {res['correct']}/{res['total']} ({res['accuracy']*100:.1f}%)")
    print(f"Benign False-Accusation   : {res['false_accusation_rate_benign']*100:.2f}%")
    print(f"False-Verification Rate   : {res['false_verification_rate']*100:.2f}%")
    if res["reference_accuracy"] is not None:
        print(f"Reference Check Accuracy  : {res['reference_accuracy']*100:.1f}%")
    lat = res["latency_us"]
    print(
        f"Steady-State Latency      : p50={lat['p50']}µs | p95={lat['p95']}µs | p99={lat['p99']}µs | max={lat['max']}µs\n"
    )
    print(f"{'Category':<30} {'Score':>10} {'Acc':>8}")
    print("-" * 50)
    for cat, stats in res["by_category"].items():
        acc = stats["correct"] / stats["total"] * 100
        print(f"{cat:<30} {stats['correct']:>4}/{stats['total']:<5} {acc:>6.1f}%")
        for fail in stats["failures"]:
            print(
                f"   MISS {fail['id']}: {'; '.join(fail['reasons'])} | {fail['text'][:70]}"
            )


def main() -> int:
    parser = argparse.ArgumentParser(description="Run CrossLingual-Takhrij-Bench")
    parser.add_argument("--bin", type=Path, default=DEFAULT_BIN, help="Path to takhrij binary")
    parser.add_argument("--dataset", type=Path, default=DEFAULT_DATASET, help="JSONL dataset path")
    parser.add_argument("--all", action="store_true", help="Run both standard and adversarial suites")
    parser.add_argument("--min-accuracy", type=float, default=1.0, help="Minimum required accuracy (0.0..1.0)")
    parser.add_argument("--json-out", type=Path, help="Optional JSON output path")
    parser.add_argument("--llm-model", help="Optional OpenAI-compatible model to benchmark")
    parser.add_argument(
        "--llm-base-url",
        default=os.environ.get("OPENAI_BASE_URL", "https://api.openai.com/v1"),
    )
    args = parser.parse_args()

    suites = (
        [("CrossLingual-Takhrij-Bench", DEFAULT_DATASET), ("Adversarial-Regression-Bench", ADVERSARIAL_DATASET)]
        if args.all
        else [(args.dataset.stem, args.dataset)]
    )

    all_results: dict[str, dict] = {}
    failed_any = False

    for title, path in suites:
        cases = load_dataset(path)
        res = run_takhrij_bench(args.bin, cases)
        print_summary(title, res)
        all_results[title] = res
        if res["accuracy"] < args.min_accuracy:
            failed_any = True

        if args.llm_model:
            api_key = os.environ.get("OPENAI_API_KEY")
            if not api_key:
                print("ERROR: Set OPENAI_API_KEY to run --llm-model evaluation.", file=sys.stderr)
                return 2
            llm_res = eval_openai_compatible(args.llm_model, args.llm_base_url, api_key, cases)
            res["llm"] = llm_res
            print(
                f"\nLLM ({llm_res['model']}): {llm_res['correct']}/{llm_res['total']} ({llm_res['accuracy']*100:.1f}%)"
            )

    if args.json_out:
        args.json_out.write_text(
            json.dumps(all_results, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
        )

    return 1 if failed_any else 0


if __name__ == "__main__":
    raise SystemExit(main())
