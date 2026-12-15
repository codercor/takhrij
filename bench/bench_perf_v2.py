#!/usr/bin/env python3
"""Release-mode performance & memory benchmark (`06 §5`):
  - 10 cold CLI starts (separate from core hot latency)
  - Core hot latency (20 warmup + 500 queries x 3 runs per locale & mode via perf_bench)
  - Peak native RSS via /usr/bin/time -l
  - WASM memory pages & bundle sizes via Node
"""

from __future__ import annotations

import json
import pathlib
import re
import statistics
import subprocess
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
CLI_BIN = ROOT / "target/release/takhrij"
PERF_BIN = ROOT / "target/release/examples/perf_bench"


def measure_cold_starts(n: int = 10) -> dict:
    req = json.dumps(
        {
            "schema_version": 2,
            "question": "Bakara 2:183",
            "input_locale": "tr",
            "output_locale": "tr",
            "previous_topic": None,
        }
    ).encode("utf-8")
    times_ms = []
    for _ in range(n):
        t0 = time.perf_counter()
        proc = subprocess.run(
            [str(CLI_BIN), "ask-v2", "--request", "-"],
            input=req,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            check=True,
        )
        assert proc.returncode == 0
        times_ms.append(round((time.perf_counter() - t0) * 1000.0, 2))
    times_ms.sort()
    return {
        "runs": n,
        "samples_ms": times_ms,
        "p50_ms": times_ms[n // 2],
        "p95_ms": times_ms[min(n - 1, int(n * 0.95))],
        "max_ms": times_ms[-1],
    }


def measure_hot_and_rss() -> tuple[dict, int | None]:
    proc = subprocess.run(
        ["/usr/bin/time", "-l", str(PERF_BIN)],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        check=True,
    )
    data = json.loads(proc.stdout)
    rss_bytes = None
    m = re.search(r"(\d+)\s+maximum resident set size", proc.stderr)
    if m:
        rss_bytes = int(m.group(1))
    return data, rss_bytes


def measure_wasm_memory() -> dict:
    js = r"""
    import { readFileSync } from 'node:fs';
    import init, { ask_v2 } from './web/pkg/takhrij_wasm.js';
    const wasmBytes = readFileSync('./web/pkg/takhrij_wasm_bg.wasm');
    const inst = await init({ module_or_path: wasmBytes });
    ask_v2({ schema_version: 2, question: 'البقرة ٢:١٨٣', input_locale: 'ar', output_locale: 'ar', previous_topic: null });
    ask_v2({ schema_version: 2, question: '“Dinde zorlama yoktur” hangi ayette geçiyor?', input_locale: 'tr', output_locale: 'tr', previous_topic: null });
    const memBytes = inst.memory.buffer.byteLength;
    console.log(JSON.stringify({
      wasm_file_bytes: wasmBytes.byteLength,
      wasm_memory_bytes: memBytes,
      wasm_memory_pages: memBytes / 65536
    }));
    """
    proc = subprocess.run(
        ["node", "--input-type=module", "-e", js],
        cwd=str(ROOT),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        check=True,
    )
    return json.loads(proc.stdout)


def main() -> None:
    cold = measure_cold_starts(10)
    hot, rss_bytes = measure_hot_and_rss()
    wasm = measure_wasm_memory()
    offline_html_bytes = (ROOT / "target/takhrij-cevrimdisi.html").stat().st_size
    cli_bytes = CLI_BIN.stat().st_size

    report = {
        "cli_binary_bytes": cli_bytes,
        "offline_html_bytes": offline_html_bytes,
        "peak_native_rss_bytes": rss_bytes,
        "peak_native_rss_mib": round(rss_bytes / (1024 * 1024), 2) if rss_bytes else None,
        "cold_cli_starts": cold,
        "core_hot_benchmark": hot,
        "wasm": wasm,
    }
    out = ROOT / "target/perf-v2.json"
    out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
