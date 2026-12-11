#!/usr/bin/env python3
"""
CrossLingual-Takhrij-Bench — Reproducible 100-case Verification Benchmark

Evaluates:
  1. `takhrij` deterministic Rust engine (accuracy, per-category breakdown,
     false-positive rate on benign personal prayers, and p50/p95/p99 latency in µs).
  2. Optional frontier LLM evaluation via OpenAI-compatible / Anthropic / Gemini APIs
     (BYO API key) on the exact same 100 cases so anyone can reproduce side-by-side results.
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
DATASET = Path(__file__).resolve().parent / "dataset.jsonl"
DEFAULT_BIN = ROOT / "target" / "release" / "takhrij"


def load_dataset() -> list[dict]:
    rows = []
    for line in DATASET.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line:
            rows.append(json.loads(line))
    return rows


def run_takhrij_bench(bin_path: Path, cases: list[dict]) -> dict:
    # Run via MCP stdio protocol in a single long-lived process so we measure TRUE
    # steady-state verification latency (excluding OS process spawn overhead!)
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
        return json.loads(line)

    # Initialize MCP session & warm up corpus once
    rpc({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {}})
    rpc(
        {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {"name": "takhrij_stats", "arguments": {}},
        }
    )

    by_cat = defaultdict(lambda: {"total": 0, "correct": 0, "failures": []})
    latencies_us: list[int] = []
    total_correct = 0
    fp_benign = 0
    total_benign = 0

    for idx, case in enumerate(cases, start=2):
        resp = rpc(
            {
                "jsonrpc": "2.0",
                "id": idx,
                "method": "tools/call",
                "params": {"name": "takhrij_verify", "arguments": {"text": case["text"]}},
            }
        )
        text_payload = resp["result"]["content"][0]["text"]
        report = json.loads(text_payload)
        got = report["verdict"]
        exp = case["expected"]
        latencies_us.append(int(report["elapsed_us"]))

        ok = got == exp
        if case["category"] == "benign_personal_prayers":
            total_benign += 1
            if got in ("flagged", "caution"):
                fp_benign += 1

        by_cat[case["category"]]["total"] += 1
        if ok:
            by_cat[case["category"]]["correct"] += 1
            total_correct += 1
        else:
            by_cat[case["category"]]["failures"].append(
                {
                    "id": case["id"],
                    "expected": exp,
                    "got": got,
                    "text": case["text"],
                    "codes": [d["code"] for d in report.get("diagnostics", [])],
                }
            )

    proc.stdin.close()
    proc.wait(timeout=5)

    lat_sorted = sorted(latencies_us)
    p50 = statistics.median(lat_sorted)
    p95 = lat_sorted[int(len(lat_sorted) * 0.95)]
    p99 = lat_sorted[int(len(lat_sorted) * 0.99)]

    return {
        "total": len(cases),
        "correct": total_correct,
        "accuracy": total_correct / len(cases),
        "false_positive_rate_benign": fp_benign / max(total_benign, 1),
        "latency_us": {"p50": p50, "p95": p95, "p99": p99, "max": max(lat_sorted)},
        "by_category": dict(by_cat),
    }


def eval_openai_compatible(model: str, base_url: str, api_key: str, cases: list[dict]) -> dict:
    """Optional BYO-API-key evaluator for comparing any OpenAI-compatible frontier LLM."""
    system_prompt = (
        "Classify the user text into EXACTLY ONE JSON field `verdict` from: "
        "`verified` (verbatim Quranic verse or authentic Ma'thur prophetic dua, including transliterations), "
        "`flagged` (corrupted/spliced Quran verse, invalid/hallucinated Quran or Hadith citation number, or fabricated/baseless Mawdu' dua/hadith/chain hoax), "
        "`caution` (weak literal hadith wording where an authentic alternative exists), "
        "`personal_or_unattributed` (benign personal prayer or ordinary non-scriptural text). "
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
        "accuracy": correct / len(cases),
        "by_category": dict(by_cat),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Run CrossLingual-Takhrij-Bench (100 cases)")
    parser.add_argument("--bin", type=Path, default=DEFAULT_BIN, help="Path to takhrij binary")
    parser.add_argument("--json-out", type=Path, help="Optional JSON output path")
    parser.add_argument("--llm-model", help="Optional OpenAI-compatible model to benchmark")
    parser.add_argument(
        "--llm-base-url",
        default=os.environ.get("OPENAI_BASE_URL", "https://api.openai.com/v1"),
    )
    args = parser.parse_args()

    cases = load_dataset()
    res = run_takhrij_bench(args.bin, cases)

    print(f"\n=== CrossLingual-Takhrij-Bench ({res['total']} cases) ===")
    print(f"Overall Accuracy      : {res['correct']}/{res['total']} ({res['accuracy']*100:.1f}%)")
    print(f"Benign False-Positive : {res['false_positive_rate_benign']*100:.1f}%")
    lat = res["latency_us"]
    print(
        f"Steady-State Latency  : p50={lat['p50']}µs | p95={lat['p95']}µs | p99={lat['p99']}µs | max={lat['max']}µs\n"
    )
    print(f"{'Category':<28} {'Score':>10} {'Acc':>8}")
    print("-" * 48)
    for cat, stats in res["by_category"].items():
        acc = stats["correct"] / stats["total"] * 100
        print(f"{cat:<28} {stats['correct']:>4}/{stats['total']:<5} {acc:>6.1f}%")
        for fail in stats["failures"]:
            print(
                f"   MISS {fail['id']}: expected={fail['expected']} got={fail['got']} codes={fail['codes']} | {fail['text'][:70]}"
            )

    if args.llm_model:
        api_key = os.environ.get("OPENAI_API_KEY")
        if not api_key:
            print("ERROR: Set OPENAI_API_KEY to run --llm-model evaluation.", file=sys.stderr)
            return 2
        llm_res = eval_openai_compatible(args.llm_model, args.llm_base_url, api_key, cases)
        res["llm"] = llm_res
        print(f"\nLLM ({llm_res['model']}): {llm_res['correct']}/{llm_res['total']} ({llm_res['accuracy']*100:.1f}%)")

    if args.json_out:
        args.json_out.write_text(json.dumps(res, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
