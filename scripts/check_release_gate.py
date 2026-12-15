#!/usr/bin/env python3
"""Release & deployment traceability gate for Takhrij V2.

Verifies:
  1. `scripts/build_question_data.py --check` passes with zero drift.
  2. Production manifest (`crates/takhrij-core/assets/questions/manifest.json`) has
     `bundle_kind == "production"` and matches the compiled CLI binary's active bundle
     when `--binary` is provided.
  3. If ANY V2 production explanation claims are enabled (`active_claim_counts > 0`),
     requires an independent blind evaluation summary JSON (digests/counts ONLY — never
     private blind question texts) whose `git_commit`, `bundle_sha256`, `rules_version`,
     `binary_sha256`, `unique_requests >= 600`, `quote_report` (>=20/20), and
     `suite_status == "PASS"` all match the exact release build!
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import pathlib
import subprocess
import sys

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO_ROOT / "bench"))
from run_acceptance import (  # noqa: E402
    BLIND_QUOTAS,
    RE_SHA256,
    _is_strict_int,
    _validate_blind_quote_report,
)

PROD_MANIFEST = REPO_ROOT / "crates/takhrij-core/assets/questions/manifest.json"
DEFAULT_BLIND_SUMMARY = REPO_ROOT / "docs/antigravity/blind-summary.json"


def sha256_file(path: pathlib.Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def current_git_commit() -> str:
    return subprocess.check_output(
        ["git", "rev-parse", "HEAD"], cwd=str(REPO_ROOT), text=True
    ).strip()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Verify Takhrij V2 release/deploy gate")
    parser.add_argument("--binary", help="Optional compiled production takhrij CLI binary")
    parser.add_argument(
        "--blind-summary",
        default=os.environ.get("TAKHRIJ_BLIND_SUMMARY", str(DEFAULT_BLIND_SUMMARY)),
        help=(
            "Path to post-commit external blind evaluation summary JSON "
            "(defaults to $TAKHRIJ_BLIND_SUMMARY or docs/antigravity/blind-summary.json; "
            "required only when active_claim_counts > 0; never requires committing back into HEAD)"
        ),
    )
    args = parser.parse_args(argv)

    # 1. Zero-drift canonical bundle verification
    subprocess.run(
        [sys.executable, "-B", str(REPO_ROOT / "scripts/build_question_data.py"), "--check"],
        cwd=str(REPO_ROOT),
        check=True,
    )

    if not PROD_MANIFEST.is_file():
        print(f"RELEASE GATE FAIL: missing {PROD_MANIFEST}", file=sys.stderr)
        return 1
    manifest_bytes = PROD_MANIFEST.read_bytes()
    manifest = json.loads(manifest_bytes.decode("utf-8"))
    bundle_sha = hashlib.sha256(manifest_bytes).hexdigest()
    rules_version = manifest.get("rules_version")
    counts = manifest.get("active_claim_counts", {})

    if manifest.get("bundle_kind") != "production":
        print(f"RELEASE GATE FAIL: bundle_kind={manifest.get('bundle_kind')!r} != 'production'", file=sys.stderr)
        return 1

    # Verify DATA_LICENSES.md matches the live production manifest digest (when checking real repo manifest)
    if PROD_MANIFEST.resolve() == (REPO_ROOT / "crates/takhrij-core/assets/questions/manifest.json").resolve():
        lic_text = (REPO_ROOT / "DATA_LICENSES.md").read_text(encoding="utf-8")
        if bundle_sha not in lic_text:
            print(
                f"RELEASE GATE FAIL: DATA_LICENSES.md does not match live production bundle_sha256={bundle_sha}",
                file=sys.stderr,
            )
            return 1

    binary_sha = None
    if args.binary:
        bin_path = pathlib.Path(args.binary)
        if not bin_path.is_file():
            print(f"RELEASE GATE FAIL: binary not found: {bin_path}", file=sys.stderr)
            return 1
        binary_sha = sha256_file(bin_path)
        probe_req = json.dumps(
            {
                "schema_version": 2,
                "question": "Bakara 2:183",
                "input_locale": "tr",
                "output_locale": "tr",
                "previous_topic": None,
            }
        )
        proc = subprocess.run(
            [str(bin_path), "ask-v2", "--request", "-"],
            input=probe_req,
            text=True,
            capture_output=True,
            check=True,
        )
        rep = json.loads(proc.stdout)
        if rep.get("bundle_sha256") != bundle_sha or rep.get("rules_version") != rules_version:
            print(
                f"RELEASE GATE FAIL: binary bundle/rules ({rep.get('bundle_sha256')}, {rep.get('rules_version')}) "
                f"!= manifest ({bundle_sha}, {rules_version})",
                file=sys.stderr,
            )
            return 1

    active_total = sum(int(counts.get(loc, 0)) for loc in ("tr", "en", "ar"))
    if active_total == 0:
        print(
            f"RELEASE GATE OK (V2 explanations gated review_pending, active_claim_counts={counts}, "
            f"bundle_sha256={bundle_sha}, rules_version={rules_version})"
        )
        return 0

    # Active V2 claims in production -> require matching independent post-commit blind summary (NO private blind questions in CI!)
    summary_path = pathlib.Path(args.blind_summary)
    if not summary_path.is_file():
        print(
            f"RELEASE GATE BLOCKED: production has active_claim_counts={counts} (>0) "
            f"but independent blind summary is missing at {summary_path}",
            file=sys.stderr,
        )
        return 1
    summary = json.loads(summary_path.read_text(encoding="utf-8"))
    commit = current_git_commit()
    failed: list[str] = []

    if summary.get("suite") != "blind":
        failed.append("suite != 'blind'")
    if summary.get("suite_status") != "PASS" or summary.get("gate_passed") is not True:
        failed.append("blind gate != PASS")

    # Strict top-level numerical consistency (rejects total=0, passed>total, booleans, or contradictory pass_rate)
    total = summary.get("total")
    passed = summary.get("passed")
    unique_requests = summary.get("unique_requests")
    real_followups = summary.get("real_followups")
    pass_rate = summary.get("pass_rate")
    if not _is_strict_int(total) or total < 600:
        failed.append(f"invalid or insufficient total: {total!r} (need >= 600)")
    if not _is_strict_int(passed) or passed < 0:
        failed.append(f"invalid passed: {passed!r}")
    elif _is_strict_int(total) and passed > total:
        failed.append(f"passed ({passed}) > total ({total})")
    if not _is_strict_int(unique_requests) or unique_requests < 600:
        failed.append(f"unique_requests < 600 ({unique_requests!r})")
    elif _is_strict_int(total) and unique_requests > total:
        failed.append(f"unique_requests ({unique_requests}) > total ({total})")
    if not _is_strict_int(real_followups) or real_followups < 60:
        failed.append(f"real_followups < 60 ({real_followups!r})")
    if (
        isinstance(pass_rate, bool)
        or not isinstance(pass_rate, (int, float))
        or (
            _is_strict_int(total)
            and total > 0
            and _is_strict_int(passed)
            and abs(float(pass_rate) - round(passed / total, 6)) > 1e-5
        )
    ):
        failed.append(f"contradictory pass_rate: {pass_rate!r} for {passed}/{total}")

    if summary.get("rules_version") != rules_version:
        failed.append("rules_version mismatch")
    if summary.get("bundle_sha256s") != [bundle_sha]:
        failed.append("bundle_sha256 mismatch")
    if summary.get("git_commit") != commit:
        failed.append(f"git_commit mismatch ({summary.get('git_commit')} != {commit})")
    if binary_sha is not None and summary.get("binary_sha256") != binary_sha:
        failed.append("binary_sha256 mismatch")

    # Dataset digest, zero critical/replay/tamper/suite/execution issues, per-locale quotas,
    # subtotal == top-level totals, and verified 20-quote report
    ds_sha = summary.get("dataset_sha256")
    if not isinstance(ds_sha, str) or not RE_SHA256.match(ds_sha) or ds_sha == "0" * 64:
        failed.append("missing or invalid dataset_sha256")
    for list_field in ("critical_errors", "replay_issues", "tamper_issues", "suite_issues"):
        val = summary.get(list_field)
        if not isinstance(val, list) or len(val) > 0:
            failed.append(f"{list_field} must be empty list")
    if "execution_errors" in summary:
        ee = summary["execution_errors"]
        if not isinstance(ee, list) or len(ee) > 0:
            failed.append("execution_errors must be empty list")

    failures = summary.get("failures")
    if not isinstance(failures, list):
        failed.append("missing failures list")
    elif _is_strict_int(total) and _is_strict_int(passed) and len(failures) != (total - passed):
        failed.append(f"failures count ({len(failures)}) != total - passed ({total - passed})")

    blg = summary.get("by_locale_group")
    if not isinstance(blg, dict):
        failed.append("missing by_locale_group quota breakdown")
    else:
        sum_blg_total = 0
        sum_blg_passed = 0
        loc_totals: dict[str, tuple[int, int]] = {}
        for loc, loc_map in blg.items():
            if not isinstance(loc_map, dict):
                failed.append(f"invalid by_locale_group[{loc}]")
                continue
            lt = 0
            lp = 0
            for grp, bucket in loc_map.items():
                if not isinstance(bucket, dict):
                    failed.append(f"invalid bucket {loc}.{grp}")
                    continue
                bt = bucket.get("total")
                bp = bucket.get("passed")
                if not _is_strict_int(bt) or not _is_strict_int(bp) or bt < 0 or bp < 0 or bp > bt:
                    failed.append(
                        f"contradictory bucket counts for {loc}.{grp}: passed={bp!r}, total={bt!r}"
                    )
                    continue
                lt += bt
                lp += bp
            loc_totals[loc] = (lt, lp)
            sum_blg_total += lt
            sum_blg_passed += lp

        for loc in ("tr", "en", "ar"):
            loc_map = blg.get(loc)
            if not isinstance(loc_map, dict):
                failed.append(f"missing by_locale_group[{loc}]")
                continue
            for grp, (min_n, min_pass) in BLIND_QUOTAS.items():
                bucket = loc_map.get(grp)
                if not isinstance(bucket, dict):
                    failed.append(f"missing quota bucket {loc}.{grp}")
                    continue
                bt = bucket.get("total")
                bp = bucket.get("passed")
                if not _is_strict_int(bt) or not _is_strict_int(bp) or bp > bt:
                    continue  # already recorded contradictory bucket above
                if bt < min_n or bp < min_pass:
                    failed.append(
                        f"quota failed for {loc}.{grp}: passed={bp}/{bt} "
                        f"(need >= {min_pass}/{min_n})"
                    )
        if _is_strict_int(total) and sum_blg_total != total:
            failed.append(f"by_locale_group total sum ({sum_blg_total}) != top-level total ({total})")
        if _is_strict_int(passed) and sum_blg_passed != passed:
            failed.append(f"by_locale_group passed sum ({sum_blg_passed}) != top-level passed ({passed})")

        by_loc = summary.get("by_input_locale")
        if isinstance(by_loc, dict):
            for loc, (lt, lp) in loc_totals.items():
                lb = by_loc.get(loc)
                if (
                    not isinstance(lb, dict)
                    or not _is_strict_int(lb.get("total"))
                    or not _is_strict_int(lb.get("passed"))
                    or lb["total"] != lt
                    or lb["passed"] != lp
                ):
                    failed.append(
                        f"by_input_locale[{loc}] ({lb!r}) disagrees with by_locale_group sum ({lp}/{lt})"
                    )

    qr = summary.get("quote_report")
    qr_errs = _validate_blind_quote_report(
        qr,
        bundle_sha,
        expected_rules_version=rules_version,
        expected_binary_sha256=binary_sha or summary.get("binary_sha256"),
        expected_git_commit=commit,
    )
    failed.extend(qr_errs)

    if failed:
        print("RELEASE GATE BLOCKED: " + "; ".join(failed), file=sys.stderr)
        return 1

    print(
        f"RELEASE GATE OK (blind PASS traced to commit={commit[:12]}, bundle_sha256={bundle_sha}, counts={counts})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
