#!/usr/bin/env python3
"""Offline regression check for Turkish questions via two fresh MCP sessions.

An answer earns one hit if at least one locator belongs to the case's any_of
list. This measures retrieval and report integrity, not theological correctness.
Skipped questions are reported but only affect the exit code with --min-hits.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
from collections import Counter
from contextlib import contextmanager
from functools import lru_cache
from pathlib import Path

BENCH = Path(__file__).resolve().parent
ROOT = BENCH.parent
COLLECTIONS = {
    "bukhari": "Sahih-i Buhârî",
    "muslim": "Sahih-i Müslim",
    "nawawi40": "İmam Nevevî Kırk Hadis",
}
PRESENTATION = {
    "reference": ("İstenen kaynak metni aşağıda yer alıyor.",),
    "passage_search": (
        "Elmalılı mealinde aramanla eşleşen ayetler aşağıda. "
        "Sonuçlar sözcük eşleşmelerine dayanır ve dinî hüküm içermez.",
        "Tarifinle eşleşen kaynak metnini inceleyebilirsin. "
        "Arama sonucu tek başına bir hüküm veya yorum doğrulamaz.",
    ),
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def intact(text):
    return isinstance(text, str) and text.strip() and "\ufffd" not in text


def load_cases(path):
    rows = []
    seen = set()
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip():
            continue
        row = json.loads(line)
        valid = (
            intact(row["id"]) and row["id"] not in seen and intact(row["question"])
            and isinstance(row["any_of"], list) and all(map(intact, row["any_of"]))
            and row["expect"] == ("answered" if row["any_of"] else "abstained")
        )
        require(valid, f"invalid or duplicate case on line {number}")
        seen.add(row["id"])
        rows.append(row)
    require(rows, "empty dataset")
    return rows


@contextmanager
def mcp(binary):
    """Return the unmodified JSON text so repeatability includes claim order."""
    with subprocess.Popen(
        [str(binary.resolve()), "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
        text=True, encoding="utf-8",
    ) as proc:
        request_id = 0

        def rpc(method, params=None):
            nonlocal request_id
            request = {"jsonrpc": "2.0", "method": method}
            if params is not None:
                request_id += 1
                request.update(id=request_id, params=params)
            proc.stdin.write(json.dumps(request) + "\n")
            proc.stdin.flush()
            if params is None:
                return
            response = json.loads(proc.stdout.readline())
            require(response.get("id") == request_id and "result" in response,
                    f"MCP request {request_id} failed: {response.get('error')}")
            return response["result"]

        def call(name, **arguments):
            result = rpc("tools/call", {"name": name, "arguments": arguments})
            text = result["content"][0]["text"]
            require(not result.get("isError"), f"{name} failed: {text}")
            return text

        try:
            rpc("initialize", {
                "protocolVersion": "2025-11-25", "capabilities": {},
                "clientInfo": {"name": "takhrij-question-bench", "version": "1"},
            })
            rpc("notifications/initialized")
            yield call
        finally:
            proc.stdin.close()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                raise
        require(proc.returncode == 0, f"MCP exited with status {proc.returncode}")


def check_source(item, call):
    """Replay each locator through the separate lookup tool, including variants."""
    require(all(intact(item[k]) for k in ("reference", "arabic", "source")),
            "empty or damaged evidence")
    [(kind, pair)] = item["locator"].items()
    require(isinstance(pair, list) and len(pair) == 2, "invalid locator")
    first, second = pair
    if kind == "quran":
        require(all(type(x) is int and x > 0 for x in pair), "invalid verse number")
        data = json.loads(call("takhrij_lookup_quran", surah=first, ayah=second))
        verse = data["verse"]
        require([verse["surah"], verse["ayah"]] == pair
                and item["reference"] == f"{data['surah_meta']['name_tr']} {first}:{second}"
                and item["source"] == "Tanzil Uthmani 1.1 · Elmalılı Hamdi Yazır"
                and item["arabic"] == verse["text_ar"]
                and intact(item["translation_tr"]) and item["translation_tr"] == verse["text_tr"],
                "verse or translation differs from lookup")
    elif kind == "hadith":
        require(all(map(intact, pair)), "invalid hadith number")
        data = json.loads(call("takhrij_lookup_hadith", collection=first, number=second))
        field = "arabic_number" if first == "muslim" else "hadith_number"
        require(item["reference"] == f"{COLLECTIONS.get(first, first)} #{second}",
                "displayed hadith reference differs from locator")
        require(item["translation_tr"] is None and any(
            [r["collection"], r[field]] == pair and r["text_ar"] == item["arabic"]
            and item["source"] == f"fawazahmed0/hadith-api@1 · {first} · sıra {r['hadith_number']}"
            for r in data["records"]
        ), "hadith differs from lookup")
    else:
        raise ValueError(f"unknown source type {kind}")
    return f"{first}:{second}"


@lru_cache(maxsize=1)
def authored_facts():
    path = ROOT / "crates/takhrij-core/assets/facts.tr.json"
    return [
        fact for topic in json.loads(path.read_text(encoding="utf-8"))
        for fact in topic["facts"]
    ]


def check_report(report, call):
    status, answer, evidence = report["status"], report["answer_tr"], report["evidence"]
    require(status in ("answered", "abstained") and intact(answer), "invalid answer")
    require(isinstance(evidence, list) and bool(evidence) == (status == "answered"),
            "evidence inconsistent with status")
    refs = [check_source(item, call) for item in evidence]
    # The frozen first version predates claim-level reports.
    if set(report) == {"status", "topic_id", "answer_tr", "evidence"}:
        return refs
    mode, claims = report["mode"], report["claims"]
    require(isinstance(claims, list), "invalid claims")
    if status == "abstained":
        require(mode == "abstained" and not claims, "abstention with claims")
    elif mode in PRESENTATION:
        require(not claims and answer in PRESENTATION[mode], "unsupported claim in lookup/search")
    else:
        require(mode == "grounded_answer" and claims, "missing grounded claims")
        rendered = []
        used = set()
        for claim in claims:
            i = claim["evidence_index"]
            require(type(i) is int and 0 <= i < len(evidence), "invalid evidence index")
            text = evidence[i]["translation_tr"] or evidence[i]["arabic"]
            require(intact(claim["anchor"]) and claim["anchor"] in text,
                    f"anchor absent from {refs[i]}")
            require(intact(claim["text_tr"]), "empty or damaged claim")
            fact = {
                "text": claim["text_tr"], "kind": claim["kind"],
                "source": evidence[i]["locator"], "anchor": claim["anchor"],
            }
            require(fact in authored_facts(), f"unauthored claim for {refs[i]}")
            rendered.append(f"{claim['text_tr']} [{i + 1}]")
            used.add(i)
        require(len(used) == len(evidence), "unreferenced evidence")
        require(answer == " ".join(rendered), "answer differs from cited claims")
    return refs


def run(args):
    cases = load_cases(args.dataset)
    print("dataset_sha256=" + hashlib.sha256(args.dataset.read_bytes()).hexdigest())
    print("binary_sha256=" + hashlib.sha256(args.bin.read_bytes()).hexdigest())
    counts = Counter()
    with mcp(args.bin) as call, mcp(args.bin) as repeat:
        for row in cases:
            arguments = {key: row[key] for key in ("question", "previous_topic") if key in row}
            raw = call("takhrij_ask", **arguments)
            stable = raw == repeat("takhrij_ask", **arguments)
            if not stable:
                counts["unstable"] += 1
                print(f"{row['id']} unstable JSON")
            report = json.loads(raw)
            try:
                refs = check_report(report, call)
            except (ValueError, TypeError, KeyError, IndexError, AttributeError) as exc:
                print(f"{row['id']} invalid report: {exc}")
                counts["invalid"] += 1
                continue
            if row["expect"] == "abstained":
                verdict = "false_accepts" if refs else "correct_abstentions"
            elif not refs:
                verdict = "skipped"
            elif set(refs).intersection(row["any_of"]):
                verdict = "hits"
                counts["hit_" + report.get("mode", "legacy")] += 1
            else:
                verdict = "incorrect_references"
            counts[verdict] += 1
            if args.details and verdict not in ("hits", "correct_abstentions"):
                reason = report.get("reason") or report.get("mode") or report["status"]
                print(f"{row['id']} {verdict} reason={reason} "
                      f"expected={row['any_of'] or 'abstained'} got={refs or 'abstained'}")

    positive = sum(row["expect"] == "answered" for row in cases)
    print(f"hits={counts['hits']}/{positive} skipped={counts['skipped']} "
          f"incorrect_references={counts['incorrect_references']}")
    print(" ".join(f"{key}={counts[key]}" for key in sorted(counts) if key.startswith("hit_")))
    print(f"correct_abstentions={counts['correct_abstentions']}/{len(cases) - positive} "
          f"false_accepts={counts['false_accepts']} "
          f"unstable={counts['unstable']} invalid={counts['invalid']}")
    if counts["hits"] < args.min_hits:
        print(f"minimum hits not reached ({args.min_hits})", file=sys.stderr)
        return 1
    return int(any(counts[k] for k in ("incorrect_references", "false_accepts", "unstable", "invalid")))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", type=Path, default=ROOT / "target/release/takhrij")
    parser.add_argument("--dataset", type=Path, default=BENCH / "questions.tr.jsonl")
    parser.add_argument("--details", action="store_true", help="list misses and grading errors")
    parser.add_argument("--min-hits", type=int, default=0, help="minimum answers with an expected reference")
    args = parser.parse_args()
    if args.min_hits < 0:
        parser.error("--min-hits cannot be negative")
    try:
        return run(args)
    except (OSError, ValueError, TypeError, KeyError, IndexError, subprocess.SubprocessError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    sys.exit(main())
