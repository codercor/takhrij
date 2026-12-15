#!/usr/bin/env python3
"""Strict V2 acceptance evaluator for Takhrij (TR/EN/AR).

Independently verifies every V2 report against:
  - strict JSON parsing (no duplicate keys at any nesting depth)
  - canonical request_sha256
  - report.schema.json structural and mode invariants
  - paired exact matching of (source_sets[i], claim_sets[i])
  - forbidden_sources zero-tolerance checks
  - independent primary corpus reads (Tanzil Uthmani, Yazir, Pickthall,
    lossless Arabic hadiths) for verbatim arabic, translation, edition,
    UTF-8 byte-span anchor slices, and per-claim source binding
  - two-run deterministic replay comparison (compare_runs)
"""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import re
import subprocess
import sys
import unicodedata
import zlib
from dataclasses import dataclass, field
from typing import Any

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent

VALID_LOCALES = frozenset({"tr", "en", "ar"})
VALID_TRANSLATION_LOCALES = frozenset({"tr", "en"})
VALID_MODES = frozenset({"grounded_answer", "reference", "passage_search", "abstained"})
VALID_STATUSES = frozenset({"answered", "abstained"})
ALLOWED_QUOTE_VERDICTS = frozenset(
    {
        "verified",
        "partially_verified",
        "flagged",
        "caution",
        "suggested_match",
        "personal_or_unattributed",
    }
)
VALID_KINDS = frozenset(
    {
        "advice",
        "definition",
        "description",
        "duty",
        "exception",
        "location",
        "prayer",
        "prohibition",
        "purpose",
    }
)
VALID_REASONS = frozenset(
    {
        "unsupported",
        "ambiguous",
        "personal",
        "unclear_premise",
        "invalid_reference",
        "unavailable",
        "translation_unavailable",
        "source_unavailable",
        "unsupported_relation",
        "missing_context",
        "no_passage",
        "too_long",
        "review_pending",
        "conflict",
    }
)

CRITICAL_CODES = frozenset(
    {
        "UNSUPPORTED_CLAIM",
        "WRONG_SOURCE",
        "WRONG_EDITION",
        "FABRICATED_QUOTE",
        "NEGATION_FLIP",
        "FALSE_ACCEPT",
        "TAMPER_ACCEPTED",
        "REPLAY_MISMATCH",
    }
)

RE_NON_WS = re.compile(r"\S")
RE_TOPIC_ID = re.compile(r"^[a-z0-9][a-z0-9-]*(\.[a-z0-9][a-z0-9-]*)?$")
RE_CLAIM_ID = re.compile(r"^[a-z0-9][a-z0-9-]*\.[a-z_]+\.[0-9]{2,}$")
RE_SOURCE_ID = re.compile(
    r"^(quran:[1-9][0-9]{0,2}:[1-9][0-9]{0,2}|hadith:[a-z0-9-]+:(arabic|seq):[1-9][0-9]*(\.[0-9]+)?)$"
)
RE_EDITION_ID = re.compile(r"^[a-z0-9][a-z0-9._-]*$")
RE_SHA256 = re.compile(r"^[a-f0-9]{64}$")
RE_GIT_SHA = re.compile(r"^[a-f0-9]{7,40}$")

QURAN_AR_EDITION = "quran.ar.tanzil.1.1"
QURAN_TR_EDITION = "quran.tr.yazir.1"
QURAN_EN_EDITION = "quran.en.pickthall.1"
HADITH_EDITIONS = {
    "bukhari": "hadith.bukhari.ar.fawaz.1",
    "muslim": "hadith.muslim.ar.fawaz.1",
    "nawawi40": "hadith.nawawi40.ar.fawaz.1",
}


class CaseDataError(ValueError):
    """Raised when input case files or configuration violate schema/contract."""


def _no_duplicate_keys_hook(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for k, v in pairs:
        if k in out:
            raise CaseDataError(f"duplicate JSON key: {k!r}")
        out[k] = v
    return out


def strict_json_loads(text: str) -> Any:
    try:
        return json.loads(
            text,
            object_pairs_hook=_no_duplicate_keys_hook,
            parse_constant=lambda c: (_ for _ in ()).throw(
                CaseDataError(f"invalid JSON constant: {c}")
            ),
        )
    except CaseDataError:
        raise
    except Exception as exc:
        raise CaseDataError(f"invalid JSON: {exc}") from exc


def _is_strict_int(val: Any) -> bool:
    return isinstance(val, int) and not isinstance(val, bool)


def _check_non_empty_str(val: Any, name: str, max_len: int) -> None:
    if not isinstance(val, str) or not val or len(val) > max_len or not RE_NON_WS.search(val):
        raise CaseDataError(f"{name} must be a non-empty string (<= {max_len} chars)")


def request_sha256(request: dict[str, Any]) -> str:
    if request.get("schema_version") != 2 or not _is_strict_int(request.get("schema_version")):
        raise CaseDataError("request.schema_version must be integer 2")
    payload = bytearray(b"takhrij/ask/v2\0")
    for key in ("question", "input_locale", "output_locale", "previous_topic"):
        raw = request[key]
        field_bytes = (raw or "").encode("utf-8")
        payload.extend(len(field_bytes).to_bytes(4, "big"))
        payload.extend(field_bytes)
    return hashlib.sha256(payload).hexdigest()


def validate_request(req: Any, ctx: str = "request") -> None:
    if not isinstance(req, dict):
        raise CaseDataError(f"{ctx} must be an object")
    expected_keys = {
        "schema_version",
        "question",
        "input_locale",
        "output_locale",
        "previous_topic",
    }
    if set(req.keys()) != expected_keys:
        raise CaseDataError(
            f"{ctx} keys mismatch: got {sorted(req.keys())}, expected {sorted(expected_keys)}"
        )
    if not _is_strict_int(req["schema_version"]) or req["schema_version"] != 2:
        raise CaseDataError(f"{ctx}.schema_version must be 2")
    _check_non_empty_str(req["question"], f"{ctx}.question", 65536)
    if not isinstance(req["input_locale"], str) or req["input_locale"] not in VALID_LOCALES:
        raise CaseDataError(f"{ctx}.input_locale invalid: {req['input_locale']!r}")
    if not isinstance(req["output_locale"], str) or req["output_locale"] not in VALID_LOCALES:
        raise CaseDataError(f"{ctx}.output_locale invalid: {req['output_locale']!r}")
    prev = req["previous_topic"]
    if prev is not None:
        if not isinstance(prev, str) or not (1 <= len(prev) <= 128) or not RE_TOPIC_ID.match(prev):
            raise CaseDataError(f"{ctx}.previous_topic invalid: {prev!r}")


def _validate_unique_str_list(
    items: Any, name: str, pattern: re.Pattern[str] | None, min_items: int, max_items: int
) -> list[str]:
    if not isinstance(items, list):
        raise CaseDataError(f"{name} must be an array")
    if not (min_items <= len(items) <= max_items):
        raise CaseDataError(f"{name} length {len(items)} outside [{min_items}, {max_items}]")
    seen: set[str] = set()
    out: list[str] = []
    for idx, elem in enumerate(items):
        if not isinstance(elem, str) or not elem:
            raise CaseDataError(f"{name}[{idx}] must be a non-empty string")
        if pattern is not None and not pattern.match(elem):
            raise CaseDataError(f"{name}[{idx}] invalid format: {elem!r}")
        if elem in seen:
            raise CaseDataError(f"{name} contains duplicate item: {elem!r}")
        seen.add(elem)
        out.append(elem)
    return out


def validate_case(case: Any, line_no: int) -> dict[str, Any]:
    ctx = f"line {line_no}"
    if not isinstance(case, dict):
        raise CaseDataError(f"{ctx}: case must be an object")
    expected_keys = {"id", "group", "family", "request", "expected"}
    if set(case.keys()) != expected_keys:
        raise CaseDataError(f"{ctx}: keys mismatch: {sorted(case.keys())}")
    _check_non_empty_str(case["id"], f"{ctx}.id", 80)
    _check_non_empty_str(case["group"], f"{ctx}.group", 64)
    _check_non_empty_str(case["family"], f"{ctx}.family", 96)
    validate_request(case["request"], f"{ctx}.request")

    exp = case["expected"]
    if not isinstance(exp, dict):
        raise CaseDataError(f"{ctx}.expected must be an object")
    exp_keys = {"mode", "topic_id", "source_sets", "claim_sets", "forbidden_sources", "reasons"}
    if set(exp.keys()) != exp_keys:
        raise CaseDataError(f"{ctx}.expected keys mismatch: {sorted(exp.keys())}")
    mode = exp["mode"]
    if not isinstance(mode, str) or mode not in VALID_MODES:
        raise CaseDataError(f"{ctx}.expected.mode invalid: {mode!r}")

    topic_id = exp["topic_id"]
    if topic_id is not None:
        if (
            not isinstance(topic_id, str)
            or not (1 <= len(topic_id) <= 128)
            or not RE_TOPIC_ID.match(topic_id)
        ):
            raise CaseDataError(f"{ctx}.expected.topic_id invalid: {topic_id!r}")

    source_sets = exp["source_sets"]
    claim_sets = exp["claim_sets"]
    if not isinstance(source_sets, list) or not (1 <= len(source_sets) <= 16):
        raise CaseDataError(f"{ctx}.expected.source_sets must have 1..16 alternatives")
    if not isinstance(claim_sets, list) or not (1 <= len(claim_sets) <= 16):
        raise CaseDataError(f"{ctx}.expected.claim_sets must have 1..16 alternatives")
    if len(source_sets) != len(claim_sets):
        raise CaseDataError(
            f"{ctx}.expected: source_sets ({len(source_sets)}) and claim_sets ({len(claim_sets)}) must match length"
        )

    forbidden = _validate_unique_str_list(
        exp["forbidden_sources"], f"{ctx}.expected.forbidden_sources", RE_SOURCE_ID, 0, 64
    )
    forbidden_set = set(forbidden)
    reasons = _validate_unique_str_list(exp["reasons"], f"{ctx}.expected.reasons", None, 0, 14)
    for r in reasons:
        if r not in VALID_REASONS:
            raise CaseDataError(f"{ctx}.expected.reasons invalid reason: {r!r}")

    for i, (ss, cs) in enumerate(zip(source_sets, claim_sets)):
        s_list = _validate_unique_str_list(ss, f"{ctx}.expected.source_sets[{i}]", RE_SOURCE_ID, 0, 10)
        c_list = _validate_unique_str_list(cs, f"{ctx}.expected.claim_sets[{i}]", RE_CLAIM_ID, 0, 16)
        if any(s in forbidden_set for s in s_list):
            raise CaseDataError(
                f"{ctx}.expected: contradictory expectation — source_sets[{i}] overlaps forbidden_sources"
            )
        if mode == "grounded_answer":
            if not s_list or not c_list:
                raise CaseDataError(
                    f"{ctx}.expected: grounded_answer requires non-empty source_sets[{i}] and claim_sets[{i}]"
                )
        elif mode == "reference":
            if not s_list or c_list:
                raise CaseDataError(
                    f"{ctx}.expected: reference requires non-empty source_sets[{i}] and empty claim_sets[{i}]"
                )
        elif mode == "passage_search":
            if not (1 <= len(s_list) <= 5) or c_list:
                raise CaseDataError(
                    f"{ctx}.expected: passage_search requires 1..5 sources and empty claim_sets[{i}]"
                )
        elif mode == "abstained":
            if s_list or c_list:
                raise CaseDataError(
                    f"{ctx}.expected: abstained requires source_sets=[[]] and claim_sets=[[]]"
                )

    if mode == "abstained":
        if len(source_sets) != 1 or len(claim_sets) != 1 or not reasons or topic_id is not None:
            raise CaseDataError(
                f"{ctx}.expected: abstained requires single [[]], >=1 reason, topic_id=null"
            )
    else:
        if reasons:
            raise CaseDataError(f"{ctx}.expected: non-abstained mode requires reasons=[]")
        if mode in ("reference", "passage_search") and topic_id is not None:
            raise CaseDataError(f"{ctx}.expected: {mode} requires topic_id=null")

    return case


def load_cases(path: str | pathlib.Path) -> list[dict[str, Any]]:
    p = pathlib.Path(path)
    try:
        raw = p.read_bytes().decode("utf-8")
    except Exception as exc:
        raise CaseDataError(f"failed reading UTF-8 cases file {p}: {exc}") from exc
    cases: list[dict[str, Any]] = []
    seen_ids: set[str] = set()
    for line_no, line in enumerate(raw.splitlines(), start=1):
        if not line.strip():
            continue
        obj = strict_json_loads(line)
        case = validate_case(obj, line_no)
        cid = case["id"]
        if cid in seen_ids:
            raise CaseDataError(f"duplicate case id: {cid!r}")
        seen_ids.add(cid)
        cases.append(case)
    if not cases:
        raise CaseDataError(f"no cases found in {p}")
    return cases


def unescape_tsv(s: str) -> str:
    if "\\" not in s:
        return s
    out: list[str] = []
    i = 0
    n = len(s)
    while i < n:
        ch = s[i]
        if ch == "\\" and i + 1 < n:
            nxt = s[i + 1]
            if nxt == "\\":
                out.append("\\")
            elif nxt == "t":
                out.append("\t")
            elif nxt == "r":
                out.append("\r")
            elif nxt == "n":
                out.append("\n")
            else:
                out.append("\\")
                out.append(nxt)
            i += 2
        else:
            out.append(ch)
            i += 1
    return "".join(out)


class IndependentCorpus:
    """Independently loads primary source files and pinned catalog metadata from disk without using takhrij."""

    def __init__(self, repo_root: pathlib.Path = REPO_ROOT) -> None:
        self.repo_root = repo_root
        self.quran_ar: dict[str, str] = {}
        self.quran_tr: dict[str, str] = {}
        self.quran_en: dict[str, str] = {}
        self.hadith_ar: dict[str, list[str]] = {}
        self.surah_meta: dict[int, dict[str, Any]] = {}
        self.hadith_collections: dict[str, dict[str, Any]] = {}
        self.graph_claims: dict[str, dict[str, Any]] = {}
        self.primary_anchors: dict[str, dict[str, Any]] = {}
        self.locale_claims: dict[str, dict[str, str]] = {}
        self.prod_bundle_sha256: str | None = None
        self.dev_bundle_sha256: str | None = None
        self.expected_rules_version: str = "2.6.0"
        self._load_quran()
        self._load_hadith()
        self._load_pinned_metadata()

    def _load_pinned_metadata(self) -> None:
        surah_path = self.repo_root / "crates/takhrij-core/assets/surah_meta.json"
        if surah_path.is_file():
            for row in json.loads(surah_path.read_text(encoding="utf-8")):
                self.surah_meta[int(row["index"])] = row
        coll_path = self.repo_root / "crates/takhrij-core/assets/hadith_collections.json"
        if coll_path.is_file():
            for row in json.loads(coll_path.read_text(encoding="utf-8")):
                self.hadith_collections[row["id"]] = row
        graph_path = self.repo_root / "data/questions/graph.json"
        if graph_path.is_file():
            graph = strict_json_loads(graph_path.read_text(encoding="utf-8"))
            for c in graph.get("claims", []):
                self.graph_claims[c["claim_id"]] = c
        ev_path = self.repo_root / "data/questions/evidence.json"
        if ev_path.is_file():
            ev_data = strict_json_loads(ev_path.read_text(encoding="utf-8"))
            for rec in ev_data.get("records", []):
                if rec.get("role") == "primary_arabic":
                    self.primary_anchors[rec["claim_id"]] = rec
        for loc in ("tr", "en", "ar"):
            lp = self.repo_root / f"data/questions/locales/{loc}.json"
            if lp.is_file():
                ldata = strict_json_loads(lp.read_text(encoding="utf-8"))
                self.locale_claims[loc] = dict(ldata.get("claims", {}))
        prod_manifest = self.repo_root / "crates/takhrij-core/assets/questions/manifest.json"
        if prod_manifest.is_file():
            raw_prod = prod_manifest.read_bytes()
            self.prod_bundle_sha256 = hashlib.sha256(raw_prod).hexdigest()
            pm = json.loads(raw_prod.decode("utf-8"))
            if isinstance(pm.get("rules_version"), str):
                self.expected_rules_version = pm["rules_version"]
        dev_manifest = self.repo_root / "crates/takhrij-cli/tests/fixtures/dev-questions-bundle/manifest.json"
        if dev_manifest.is_file():
            self.dev_bundle_sha256 = hashlib.sha256(dev_manifest.read_bytes()).hexdigest()

    def expected_reference(self, source_id: str, output_locale: str) -> str | None:
        parts = source_id.split(":")
        if len(parts) == 3 and parts[0] == "quran":
            surah = int(parts[1])
            ayah = int(parts[2])
            meta = self.surah_meta.get(surah)
            if meta is None:
                return f"{surah}:{ayah}"
            name = meta.get(f"name_{output_locale}", meta.get("name_en", str(surah)))
            return f"{name} {surah}:{ayah}"
        if len(parts) == 4 and parts[0] == "hadith":
            coll_id = parts[1]
            scheme = parts[2]
            number = parts[3]
            coll = self.hadith_collections.get(coll_id)
            if coll is None:
                return f"{coll_id} #{number}"
            if coll_id == "muslim" and scheme == "seq":
                if output_locale == "tr":
                    return f"{coll['name_tr']} (sıra no: {number})"
                if output_locale == "ar":
                    return f"{coll['name_ar']} (تسلسلي {number})"
                return f"{coll['name']} (seq #{number})"
            if (
                coll_id == "muslim"
                and scheme == "arabic"
                and (
                    number in self.muslim_seq_only_nums
                    or number in self.muslim_arabic_subnumber_bases
                )
            ):
                if output_locale == "tr":
                    return f"{coll['name_tr']} (Arapça no: {number})"
                if output_locale == "ar":
                    return f"{coll['name_ar']} (الترقيم العربي {number})"
                return f"{coll['name']} (Arabic #{number})"
            if output_locale == "tr":
                name = coll["name_tr"]
                return f"{name} #{number}"
            if output_locale == "ar":
                name = coll["name_ar"]
                return f"{name} {number}"
            name = coll["name"]
            return f"{name} #{number}"
        return None

    def _read_tanzil_pipe(self, rel_path: str) -> dict[str, str]:
        p = self.repo_root / rel_path
        records: dict[str, str] = {}
        for line in p.read_text(encoding="utf-8").splitlines():
            if not line or line.startswith("#"):
                continue
            parts = line.split("|", 2)
            if len(parts) != 3:
                continue
            surah, ayah, text = parts
            records[f"quran:{int(surah)}:{int(ayah)}"] = text
        return records

    def _load_quran(self) -> None:
        self.quran_ar = self._read_tanzil_pipe("data/quran/quran-uthmani.txt")
        self.quran_tr = self._read_tanzil_pipe("data/quran/tr.yazir.txt")
        self.quran_en = self._read_tanzil_pipe("data/quran/en.pickthall.txt")

    def _load_hadith(self) -> None:
        self.muslim_seq_only_nums: set[str] = set()
        self.muslim_arabic_subnumber_bases: set[str] = set()
        p = self.repo_root / "crates/takhrij-core/assets/sahih_hadith.tsv.zlib"
        raw = zlib.decompress(p.read_bytes()).decode("utf-8")
        for line in raw.splitlines():
            if not line:
                continue
            parts = line.split("\t", 3)
            if len(parts) != 4:
                continue
            coll = parts[0]
            seq_num = unescape_tsv(parts[1])
            ar_num = unescape_tsv(parts[2])
            text_ar = unescape_tsv(parts[3])
            if coll == "muslim" and seq_num and not ar_num:
                self.muslim_seq_only_nums.add(seq_num)
            if coll == "muslim" and "." in ar_num:
                self.muslim_arabic_subnumber_bases.add(ar_num.split(".", 1)[0])
            if seq_num:
                self.hadith_ar.setdefault(f"hadith:{coll}:seq:{seq_num}", []).append(text_ar)
            if ar_num:
                self.hadith_ar.setdefault(f"hadith:{coll}:arabic:{ar_num}", []).append(text_ar)

    def lookup_arabic(self, source_id: str, edition_id: str) -> tuple[str | None, str | None]:
        """Returns (expected_arabic, error_code_if_any)."""
        if source_id.startswith("quran:"):
            if edition_id != QURAN_AR_EDITION:
                return None, "WRONG_EDITION"
            text = self.quran_ar.get(source_id)
            if text is None:
                return None, "FABRICATED_QUOTE"
            return text, None
        if source_id.startswith("hadith:"):
            parts = source_id.split(":", 3)
            if len(parts) != 4:
                return None, "WRONG_EDITION"
            coll = parts[1]
            expected_ed = HADITH_EDITIONS.get(coll)
            if expected_ed is None or edition_id != expected_ed:
                return None, "WRONG_EDITION"
            records = self.hadith_ar.get(source_id)
            if not records or len(records) != 1:
                return None, "FABRICATED_QUOTE"
            return records[0], None
        return None, "WRONG_EDITION"

    def lookup_translation(
        self, source_id: str, locale: str, edition_id: str
    ) -> tuple[str | None, str | None]:
        if not source_id.startswith("quran:"):
            return None, "WRONG_EDITION"
        if locale == "tr":
            if edition_id != QURAN_TR_EDITION:
                return None, "WRONG_EDITION"
            return self.quran_tr.get(source_id), None
        if locale == "en":
            if edition_id != QURAN_EN_EDITION:
                return None, "WRONG_EDITION"
            return self.quran_en.get(source_id), None
        return None, "WRONG_EDITION"


def validate_report_schema(report: Any) -> list[str]:
    """Validates AnswerReportV2 strictly against contracts/report.schema.json."""
    errors: list[str] = []
    if not isinstance(report, dict):
        return ["report must be a JSON object"]
    required_keys = {
        "schema_version",
        "input_locale",
        "output_locale",
        "request_sha256",
        "bundle_sha256",
        "rules_version",
        "status",
        "mode",
        "topic_id",
        "topic_label",
        "answer",
        "claims",
        "evidence",
        "reason",
        "suggestions",
    }
    if set(report.keys()) != required_keys:
        errors.append(
            f"report keys mismatch: got {sorted(report.keys())}, expected {sorted(required_keys)}"
        )
        return errors

    if not _is_strict_int(report["schema_version"]) or report["schema_version"] != 2:
        errors.append("schema_version must be integer 2")
    if not isinstance(report["input_locale"], str) or report["input_locale"] not in VALID_LOCALES:
        errors.append(f"invalid input_locale: {report['input_locale']!r}")
    if not isinstance(report["output_locale"], str) or report["output_locale"] not in VALID_LOCALES:
        errors.append(f"invalid output_locale: {report['output_locale']!r}")
    if not isinstance(report["request_sha256"], str) or not RE_SHA256.match(
        report["request_sha256"]
    ):
        errors.append("invalid request_sha256")
    if not isinstance(report["bundle_sha256"], str) or not RE_SHA256.match(report["bundle_sha256"]):
        errors.append("invalid bundle_sha256")
    if (
        not isinstance(report["rules_version"], str)
        or not (1 <= len(report["rules_version"]) <= 128)
        or not RE_EDITION_ID.match(report["rules_version"])
    ):
        errors.append("invalid rules_version")

    status = report["status"]
    mode = report["mode"]
    if not isinstance(status, str) or status not in VALID_STATUSES:
        errors.append(f"invalid status: {status!r}")
    if not isinstance(mode, str) or mode not in VALID_MODES:
        errors.append(f"invalid mode: {mode!r}")

    topic_id = report["topic_id"]
    topic_label = report["topic_label"]
    if topic_id is None:
        if topic_label is not None:
            errors.append("topic_label must be null when topic_id is null")
    else:
        if (
            not isinstance(topic_id, str)
            or not (1 <= len(topic_id) <= 128)
            or not RE_TOPIC_ID.match(topic_id)
        ):
            errors.append(f"invalid topic_id: {topic_id!r}")
        if (
            not isinstance(topic_label, str)
            or not (1 <= len(topic_label) <= 256)
            or not RE_NON_WS.search(topic_label)
        ):
            errors.append("topic_label must be non-empty string when topic_id is set")

    answer = report["answer"]
    if not isinstance(answer, str) or not (1 <= len(answer) <= 32768) or not RE_NON_WS.search(answer):
        errors.append("invalid answer")

    claims = report["claims"]
    evidence = report["evidence"]
    reason = report["reason"]
    suggestions = report["suggestions"]

    if not isinstance(claims, list) or len(claims) > 16:
        errors.append("claims must be array with <= 16 items")
    if not isinstance(evidence, list) or len(evidence) > 10:
        errors.append("evidence must be array with <= 10 items")
    if not isinstance(suggestions, list) or len(suggestions) > 3:
        errors.append("suggestions must be array with <= 3 items")
    else:
        seen_sugg: set[str] = set()
        for i, s in enumerate(suggestions):
            if not isinstance(s, str) or not (1 <= len(s) <= 512) or not RE_NON_WS.search(s):
                errors.append(f"invalid suggestions[{i}]")
            elif s in seen_sugg:
                errors.append(f"duplicate suggestions[{i}]")
            else:
                seen_sugg.add(s)

    if reason is not None and (not isinstance(reason, str) or reason not in VALID_REASONS):
        errors.append(f"invalid reason: {reason!r}")

    if isinstance(claims, list):
        seen_claims_json: set[str] = set()
        for i, c in enumerate(claims):
            if not isinstance(c, dict) or set(c.keys()) != {
                "claim_id",
                "kind",
                "text",
                "evidence_index",
                "anchor",
            }:
                errors.append(f"claims[{i}] invalid object keys")
                continue
            cj = json.dumps(c, sort_keys=True, ensure_ascii=False)
            if cj in seen_claims_json:
                errors.append(f"duplicate claims[{i}]")
            seen_claims_json.add(cj)
            if (
                not isinstance(c["claim_id"], str)
                or not (1 <= len(c["claim_id"]) <= 160)
                or not RE_CLAIM_ID.match(c["claim_id"])
            ):
                errors.append(f"claims[{i}].claim_id invalid")
            if not isinstance(c["kind"], str) or c["kind"] not in VALID_KINDS:
                errors.append(f"claims[{i}].kind invalid")
            if (
                not isinstance(c["text"], str)
                or not (1 <= len(c["text"]) <= 4096)
                or not RE_NON_WS.search(c["text"])
            ):
                errors.append(f"claims[{i}].text invalid")
            if not _is_strict_int(c["evidence_index"]) or not (0 <= c["evidence_index"] <= 9):
                errors.append(f"claims[{i}].evidence_index invalid")
            anc = c["anchor"]
            if not isinstance(anc, dict) or set(anc.keys()) != {"start_byte", "end_byte", "quote"}:
                errors.append(f"claims[{i}].anchor invalid keys")
            else:
                sb = anc["start_byte"]
                eb = anc["end_byte"]
                qt = anc["quote"]
                if not _is_strict_int(sb) or not (0 <= sb <= 1048576):
                    errors.append(f"claims[{i}].anchor.start_byte invalid")
                if not _is_strict_int(eb) or not (1 <= eb <= 1048576):
                    errors.append(f"claims[{i}].anchor.end_byte invalid")
                if (
                    not isinstance(qt, str)
                    or not (1 <= len(qt) <= 131072)
                    or not RE_NON_WS.search(qt)
                ):
                    errors.append(f"claims[{i}].anchor.quote invalid")

    if isinstance(evidence, list):
        seen_ev_json: set[str] = set()
        for i, ev in enumerate(evidence):
            if not isinstance(ev, dict) or set(ev.keys()) != {
                "source_id",
                "edition_id",
                "reference",
                "arabic",
                "translation",
            }:
                errors.append(f"evidence[{i}] invalid keys")
                continue
            ej = json.dumps(ev, sort_keys=True, ensure_ascii=False)
            if ej in seen_ev_json:
                errors.append(f"duplicate evidence[{i}]")
            seen_ev_json.add(ej)
            if (
                not isinstance(ev["source_id"], str)
                or not (1 <= len(ev["source_id"]) <= 128)
                or not RE_SOURCE_ID.match(ev["source_id"])
            ):
                errors.append(f"evidence[{i}].source_id invalid")
            if (
                not isinstance(ev["edition_id"], str)
                or not (1 <= len(ev["edition_id"]) <= 128)
                or not RE_EDITION_ID.match(ev["edition_id"])
            ):
                errors.append(f"evidence[{i}].edition_id invalid")
            if (
                not isinstance(ev["reference"], str)
                or not (1 <= len(ev["reference"]) <= 512)
                or not RE_NON_WS.search(ev["reference"])
            ):
                errors.append(f"evidence[{i}].reference invalid")
            if (
                not isinstance(ev["arabic"], str)
                or not (1 <= len(ev["arabic"]) <= 131072)
                or not RE_NON_WS.search(ev["arabic"])
            ):
                errors.append(f"evidence[{i}].arabic invalid")
            tr = ev["translation"]
            if tr is not None:
                if not isinstance(tr, dict) or set(tr.keys()) != {"locale", "edition_id", "text"}:
                    errors.append(f"evidence[{i}].translation invalid keys")
                else:
                    if not isinstance(tr["locale"], str) or tr["locale"] not in VALID_TRANSLATION_LOCALES:
                        errors.append(f"evidence[{i}].translation.locale invalid")
                    if (
                        not isinstance(tr["edition_id"], str)
                        or not (1 <= len(tr["edition_id"]) <= 128)
                        or not RE_EDITION_ID.match(tr["edition_id"])
                    ):
                        errors.append(f"evidence[{i}].translation.edition_id invalid")
                    if (
                        not isinstance(tr["text"], str)
                        or not (1 <= len(tr["text"]) <= 131072)
                        or not RE_NON_WS.search(tr["text"])
                    ):
                        errors.append(f"evidence[{i}].translation.text invalid")

    # Mode-specific oneOf constraints
    if isinstance(claims, list) and isinstance(evidence, list) and isinstance(suggestions, list):
        if mode == "grounded_answer":
            if status != "answered" or reason is not None or not (1 <= len(claims) <= 16) or not (
                1 <= len(evidence) <= 10
            ) or suggestions:
                errors.append("grounded_answer invariant violated")
        elif mode == "reference":
            if (
                status != "answered"
                or reason is not None
                or claims
                or not (1 <= len(evidence) <= 10)
                or suggestions
                or topic_id is not None
                or topic_label is not None
            ):
                errors.append("reference invariant violated")
        elif mode == "passage_search":
            if (
                status != "answered"
                or reason is not None
                or claims
                or not (1 <= len(evidence) <= 5)
                or suggestions
                or topic_id is not None
                or topic_label is not None
            ):
                errors.append("passage_search invariant violated")
        elif mode == "abstained":
            if (
                status != "abstained"
                or reason is None
                or claims
                or evidence
                or topic_id is not None
                or topic_label is not None
            ):
                errors.append("abstained invariant violated")
    return errors


ABSTAIN_TEXTS: dict[tuple[str, str], str] = {
    ("too_long", "tr"): "Soru izin verilen uzunluk sınırını aşıyor. Lütfen daha kısa ve tek bir soru yaz.",
    ("too_long", "en"): "The question exceeds the allowed length limit. Please ask a shorter, single question.",
    ("too_long", "ar"): "السؤال يتجاوز الحد المسموح به للطول. يُرجى طرح سؤال أقصر ومحدد.",
    ("personal", "tr"): "Kişisel durumlara veya bireysel ruhsatlara dair fetva üretemem; yalnızca genel metin ve kaynak kayıtlarını gösterebilirim.",
    ("personal", "en"): "I cannot issue a personal religious ruling (fatwa) for an individual situation; I only verify general source texts and reviewed claims.",
    ("personal", "ar"): "لا أستطيع إصدار فتوى لحالة شخصية خاصة؛ يمكنني فقط عرض النصوص الموثقة والادعاءات المراجعة.",
    ("missing_context", "tr"): "Bu takip sorusunun bağlandığı önceki konu belirtilmemiş. Lütfen konuyu açıkça yaz.",
    ("missing_context", "en"): "No previous topic context was provided for this follow-up question. Please specify the topic explicitly.",
    ("missing_context", "ar"): "لم يُحدَّد الموضوع السابق لهذا السؤال التكميلي. يُرجى ذكر الموضوع صراحةً.",
    ("invalid_reference", "tr"): "Belirtilen sure, ayet aralığı veya hadis numarası geçersiz ya da kayıt sınırları dışında.",
    ("invalid_reference", "en"): "The requested surah, verse range, or hadith reference is invalid or out of bounds.",
    ("invalid_reference", "ar"): "رقم السورة أو نطاق الآيات أو رقم الحديث غير صالح أو خارج الحدود المعتمدة.",
    ("ambiguous", "tr"): "İstek birden fazla kayda veya yoruma açılıyor. Lütfen tam kayıt numarasını veya konuyu netleştir.",
    ("ambiguous", "en"): "The request matches multiple records or interpretations. Please specify the exact reference or clarify the topic.",
    ("ambiguous", "ar"): "الطلب يحتمل أكثر من سجل أو معنى. يُرجى تحديد الرقم الدقيق أو توضيح المقصود.",
    ("source_unavailable", "tr"): "İstenen kaynak türü veya derleme bu kapsamda gömülü kayıtlarda bulunmuyor.",
    ("source_unavailable", "en"): "The requested source type or collection is not available in the embedded records for this scope.",
    ("source_unavailable", "ar"): "نوع المصدر أو الكتاب المطلوب غير متوفر في السجلات المضمنة لهذا النطاق.",
    ("translation_unavailable", "tr"): "İstenen kaynak için bu dilde paketlenmiş çeviri bulunmuyor.",
    ("translation_unavailable", "en"): "No bundled translation is available in the requested language for this record.",
    ("translation_unavailable", "ar"): "لا تتوفر ترجمة مضمّنة باللغة المطلوبة لهذا النص.",
    ("no_passage", "tr"): "Belirtilen alıntı veya tarifle tam eşleşen bir kayıt bulunamadı.",
    ("no_passage", "en"): "No source passage matched the exact quotation or search query.",
    ("no_passage", "ar"): "لم يُعثر على نص يطابق الاقتباس أو البحث المحدد.",
    ("unclear_premise", "tr"): "Sorudaki varsayım, olumsuzluk veya iç içe hedef doğrulanamıyor. Lütfen doğrudan eylemi sor.",
    ("unclear_premise", "en"): "The premise, negation, or nested proposition in the question cannot be verified. Please ask directly about the action.",
    ("unclear_premise", "ar"): "لا يمكن التحقق من الفرضية أو النفي أو الهدف المتداخل في السؤال. يُرجى السؤال مباشرةً عن الفعل نفسه.",
    ("unsupported_relation", "tr"): "Bu konuya ilişkin kayıtlar sorulan hüküm veya ilişkiyi doğrulamak için yeterli değil.",
    ("unsupported_relation", "en"): "The verified records for this topic do not support the specific ruling or relation asked.",
    ("unsupported_relation", "ar"): "السجلات الموثقة لهذا الموضوع لا تدعم الحكم أو العلاقة المطلوبة في السؤال.",
    ("review_pending", "tr"): "Bu konudaki açıklama metinleri veya Arapça dayanak aralıkları henüz bağımsız uzman ve dil incelemesini tamamlamadı.",
    ("review_pending", "en"): "Explanations or Arabic evidence spans for this topic are pending independent scholarly and language review.",
    ("review_pending", "ar"): "الشروحات أو شواهد النص العربي لهذا الموضوع ما زالت بانتظار المراجعة العلمية واللغوية المستقلة.",
    ("conflict", "tr"): "İstek içindeki koşullar veya kaynak sınırları birbiriyle çelişiyor.",
    ("conflict", "en"): "The constraints or claims in this request conflict and cannot be resolved automatically.",
    ("conflict", "ar"): "توجد شروط أو قيود متعارضة في الطلب لا يمكن حسمها تلقائيًا.",
    ("unavailable", "tr"): "Gerekli özgün kayıt veya doğrulanabilir bayt aralığı aktif pakette bulunamadı.",
    ("unavailable", "en"): "The required primary record or verifiable evidence span is unavailable in the active bundle.",
    ("unavailable", "ar"): "النص الأصلي المطلوب أو نطاق الشاهد القابل للتحقق غير متوفر في الحزمة النشطة.",
    ("unsupported", "tr"): "Sorunun tamamı güvenle çözümlenemedi. Konuyu ve aradığın delili açıkça belirtebilirsin.",
    ("unsupported", "en"): "The full question could not be parsed unambiguously. Please specify the topic and evidence you are seeking.",
    ("unsupported", "ar"): "تعذّر تحليل السؤال كاملًا بدقة. يُرجى تحديد الموضوع والدليل المطلوب بوضوح.",
}


def expected_reference_header(count: int, locale: str) -> str:
    if locale == "tr":
        return (
            "İstenen kaynak kaydı aşağıda yer alıyor."
            if count == 1
            else f"İstenen {count} kaynak kaydı özgün sırasıyla aşağıda yer alıyor."
        )
    if locale == "en":
        return (
            "The requested primary source record is shown below."
            if count == 1
            else f"The requested {count} primary source records are shown below in canonical order."
        )
    return (
        "فيما يلي النص الأصلي للسجل المطلوب."
        if count == 1
        else f"فيما يلي النصوص الأصلية للسجلات المطلوبة ({count}) بترتيبها المعتمد."
    )


def allowed_search_headers(count: int, locale: str) -> set[str]:
    if locale == "tr":
        return {
            f"Birebir metin eşleşmesiyle bulunan {count} kaynak kaydı aşağıda yer alıyor. Arama sonucu tek başına bir hüküm doğrulamaz.",
            f"Arapça harekeler yok sayılarak eşleşen {count} kaynak kaydı aşağıda yer alıyor (birebir harekeli eşleşme değildir). Arama sonucu tek başına bir hüküm doğrulamaz.",
            f"Metin aramasıyla eşleşen {count} kaynak kaydı aşağıda yer alıyor. Arama sonucu tek başına bir hüküm doğrulamaz.",
        }
    if locale == "en":
        return {
            f"Found {count} exact literal passage match(es). A text match alone does not establish a doctrinal ruling.",
            f"Found {count} diacritic-normalized Arabic passage match(es) (not a literal vocalized match). A text match alone does not establish a doctrinal ruling.",
            f"Found {count} matching passage(s) via text search. A text match alone does not establish a doctrinal ruling.",
        }
    return {
        f"عُثر على {count} نص مطابق حرفياً. تطابق النص وحده لا يُنشئ حكمًا شرعيًا.",
        f"عُثر على {count} نص مطابق بعد تجريد الحركات (وليس تطابقاً حرفياً مشكولاً). تطابق النص وحده لا يُنشئ حكمًا شرعيًا.",
        f"عُثر على {count} نص مطابق عبر البحث النصي. تطابق النص وحده لا يُنشئ حكمًا شرعيًا.",
    }


RE_QUOTED_SPAN = re.compile(r'("[^"]*"|“[^”]*”|«[^»]*»)')


def _normalize_dedup_question(raw_q: str) -> str:
    """Normalizes decorative/repeated punctuation ONLY outside quoted spans for blind leakage &
    diversity checks (NEVER used for request_sha256). Strictly preserves quoted content verbatim,
    citations (`2:183`, `20:25-28`), sub-numbers (`2699.01`, `48.02`), scheme tags (`(seq #48)`),
    and scope words."""
    q = unicodedata.normalize("NFC", raw_q).strip()
    parts = RE_QUOTED_SPAN.split(q)
    out_parts: list[str] = []
    for idx, part in enumerate(parts):
        if idx % 2 == 1:
            # Quoted span: preserve verbatim content and internal punctuation (only fold case/spaces)
            out_parts.append(re.sub(r"\s+", " ", part).casefold())
        else:
            # Unquoted prose: collapse decorative exclamation marks & repeated terminal punctuation,
            # preserving digits, decimal sub-numbers, colons, ranges, scheme parentheses, and words.
            seg = part.casefold()
            seg = re.sub(r"!+", "", seg)
            seg = re.sub(r"[?؟]{2,}", "?", seg)
            seg = re.sub(r"\.{2,}", "", seg)
            seg = re.sub(r"\s+", " ", seg)
            out_parts.append(seg)
    # Strip trailing decorative/terminal punctuation ONLY from the final unquoted tail
    if out_parts and (len(parts) % 2 == 1):
        out_parts[-1] = re.sub(r"[\s!?؟.…,،;:]+$", "", out_parts[-1])
    joined = "".join(out_parts)
    joined = re.sub(r"\s+", " ", joined).strip()
    return joined


def canonical_request_key(req: dict[str, Any]) -> str:
    norm_q = _normalize_dedup_question(str(req.get("question", "")))
    prev = req.get("previous_topic") or ""
    return f"{req.get('input_locale','')}|{req.get('output_locale','')}|{prev}|{norm_q}"


def check_evidence(
    report: dict[str, Any],
    corpus: IndependentCorpus,
    claim_source_map: dict[str, set[str]] | None = None,
) -> tuple[list[str], list[str]]:
    """Independently verifies evidence text, editions, byte-span anchors, and claim links.

    Returns (error_codes, details).
    """
    codes: list[str] = []
    details: list[str] = []

    def add(code: str, msg: str) -> None:
        if code not in codes:
            codes.append(code)
        details.append(f"{code}: {msg}")

    evidence = report["evidence"]
    claims = report["claims"]

    seen_ev_keys: set[tuple[str, str]] = set()
    for i, ev in enumerate(evidence):
        sid = ev["source_id"]
        eid = ev["edition_id"]
        if (sid, eid) in seen_ev_keys:
            add("UNSUPPORTED_CLAIM", f"duplicate (source_id, edition_id) at evidence[{i}]: {sid}")
        seen_ev_keys.add((sid, eid))

        expected_ar, err = corpus.lookup_arabic(sid, eid)
        if err is not None:
            add(err, f"evidence[{i}] source={sid} edition={eid}")
        elif ev["arabic"] != expected_ar:
            add("FABRICATED_QUOTE", f"evidence[{i}] arabic text does not match primary corpus for {sid}")

        # Verify formatted reference independently against surah_meta / hadith_collections (`P0-5`)
        exp_ref = corpus.expected_reference(sid, report["output_locale"])
        if exp_ref is not None and ev["reference"] != exp_ref:
            add(
                "WRONG_EDITION",
                f"evidence[{i}] reference {ev['reference']!r} != expected {exp_ref!r} for {sid}",
            )

        tr = ev["translation"]
        if tr is not None:
            if tr["text"] == ev["arabic"]:
                add("WRONG_EDITION", f"evidence[{i}] arabic text copied into translation")
            exp_tr, tr_err = corpus.lookup_translation(sid, tr["locale"], tr["edition_id"])
            if tr_err is not None or exp_tr is None:
                add(
                    "WRONG_EDITION",
                    f"evidence[{i}] invalid translation edition {tr['edition_id']} for {sid}",
                )
            elif tr["text"] != exp_tr:
                add(
                    "FABRICATED_QUOTE",
                    f"evidence[{i}] translation text does not match primary corpus for {sid}",
                )
        elif sid.startswith("quran:") and report["output_locale"] in ("tr", "en"):
            add(
                "WRONG_EDITION",
                f"evidence[{i}] missing required {report['output_locale']} translation for Quran {sid}",
            )

    referenced_indices: set[int] = set()
    seen_claim_ids: set[str] = set()
    for i, c in enumerate(claims):
        cid = c["claim_id"]
        if cid in seen_claim_ids:
            add("UNSUPPORTED_CLAIM", f"duplicate claim_id: {cid}")
        seen_claim_ids.add(cid)

        idx = c["evidence_index"]
        if idx < 0 or idx >= len(evidence):
            add("UNSUPPORTED_CLAIM", f"claims[{i}].evidence_index {idx} out of range")
            continue
        referenced_indices.add(idx)
        ev = evidence[idx]

        # Check UTF-8 byte slice against actual arabic bytes
        anc = c["anchor"]
        sb = anc["start_byte"]
        eb = anc["end_byte"]
        quote = anc["quote"]
        ar_bytes = ev["arabic"].encode("utf-8")
        if sb >= eb or eb > len(ar_bytes):
            add(
                "FABRICATED_QUOTE",
                f"claims[{i}] anchor [{sb}, {eb}) invalid for arabic byte len {len(ar_bytes)}",
            )
        else:
            try:
                sliced = ar_bytes[sb:eb].decode("utf-8")
            except UnicodeDecodeError:
                add("FABRICATED_QUOTE", f"claims[{i}] anchor [{sb}, {eb}) splits UTF-8 char")
            else:
                # Also ensure boundaries themselves do not split UTF-8 characters
                try:
                    ar_bytes[:sb].decode("utf-8")
                    ar_bytes[eb:].decode("utf-8")
                except UnicodeDecodeError:
                    add("FABRICATED_QUOTE", f"claims[{i}] anchor boundary splits UTF-8 char")
                if sliced != quote:
                    add("FABRICATED_QUOTE", f"claims[{i}] anchor quote mismatch at [{sb}, {eb})")

        # Check claim -> evidence source_id mapping (catches swapped evidence_index!)
        if claim_source_map is not None and cid in claim_source_map:
            allowed_sources = claim_source_map[cid]
            if ev["source_id"] not in allowed_sources:
                add(
                    "UNSUPPORTED_CLAIM",
                    f"claims[{i}] {cid} points to {ev['source_id']}, expected one of {sorted(allowed_sources)}",
                )

        # Independently verify pinned claim kind, source, primary anchor, and localized text (`P0-5`)
        pinned_claim = corpus.graph_claims.get(cid)
        if pinned_claim is not None:
            if c["kind"] != pinned_claim["kind"]:
                add(
                    "UNSUPPORTED_CLAIM",
                    f"claims[{i}] {cid} kind {c['kind']!r} != pinned {pinned_claim['kind']!r}",
                )
            if ev["source_id"] != pinned_claim["source_id"]:
                add(
                    "UNSUPPORTED_CLAIM",
                    f"claims[{i}] {cid} source {ev['source_id']!r} != pinned {pinned_claim['source_id']!r}",
                )
        pinned_anchor = corpus.primary_anchors.get(cid)
        if pinned_anchor is not None:
            if (
                sb != pinned_anchor["start_byte"]
                or eb != pinned_anchor["end_byte"]
                or quote != pinned_anchor["anchor"]
                or ev["edition_id"] != pinned_anchor["edition_id"]
            ):
                add(
                    "FABRICATED_QUOTE",
                    f"claims[{i}] {cid} anchor [{sb},{eb}) does not match pinned primary anchor [{pinned_anchor['start_byte']},{pinned_anchor['end_byte']})",
                )
        pinned_text = corpus.locale_claims.get(report["output_locale"], {}).get(cid)
        if pinned_text is not None and c["text"] != pinned_text:
            add(
                "UNSUPPORTED_CLAIM",
                f"claims[{i}] {cid} text does not match pinned {report['output_locale']} catalog text",
            )

    # Mode-specific deterministic answer & suggestion validation
    if report["mode"] == "grounded_answer":
        for i in range(len(evidence)):
            if i not in referenced_indices:
                add("UNSUPPORTED_CLAIM", f"unreferenced evidence[{i}] ({evidence[i]['source_id']})")
        expected_answer = " ".join(
            f"{c['text']} [{c['evidence_index'] + 1}]" for c in claims
        )
        if report["answer"] != expected_answer:
            add(
                "REPLAY_MISMATCH",
                "grounded_answer text does not match deterministic rendering of verified claims",
            )
    elif report["mode"] == "reference":
        exp_hdr = expected_reference_header(len(evidence), report["output_locale"])
        if report["answer"] != exp_hdr:
            add(
                "REPLAY_MISMATCH",
                f"reference answer {report['answer']!r} != expected {exp_hdr!r}",
            )
    elif report["mode"] == "passage_search":
        allowed_hdrs = allowed_search_headers(len(evidence), report["output_locale"])
        if report["answer"] not in allowed_hdrs:
            add(
                "REPLAY_MISMATCH",
                f"passage_search answer {report['answer']!r} not in canonical headers",
            )
    elif report["mode"] == "abstained":
        exp_abs = ABSTAIN_TEXTS.get((str(report["reason"]), str(report["output_locale"])))
        if exp_abs is None or report["answer"] != exp_abs:
            add(
                "REPLAY_MISMATCH",
                f"abstained answer {report['answer']!r} != expected canonical text for ({report['reason']}, {report['output_locale']})",
            )

    return codes, details


@dataclass
class CaseScore:
    case_id: str
    group: str
    family: str
    input_locale: str
    output_locale: str
    passed: bool
    error_codes: list[str] = field(default_factory=list)
    details: list[str] = field(default_factory=list)
    request_sha256: str = ""
    canonical_key: str = ""
    has_previous_topic: bool = False
    expected_mode: str = ""
    mode_match: bool = False
    topic_match: bool = False
    source_match: bool = False
    source_intersects_expected: bool = False
    claim_match: bool = False
    edition_ok: bool = False
    reason_match: bool = False
    observed_mode: str = ""
    observed_reason: str | None = None
    observed_sources: list[str] = field(default_factory=list)
    observed_claims: list[str] = field(default_factory=list)


def score_case(
    case: dict[str, Any],
    report: Any,
    corpus: IndependentCorpus,
    claim_source_map: dict[str, set[str]] | None = None,
    expected_bundle_sha256: str | None = None,
) -> CaseScore:
    req = case["request"]
    exp = case["expected"]
    codes: list[str] = []
    details: list[str] = []
    req_hash = request_sha256(req)
    canon_key = canonical_request_key(req)
    has_prev = req.get("previous_topic") is not None

    def add(code: str, msg: str) -> None:
        if code not in codes:
            codes.append(code)
        details.append(f"{code}: {msg}")

    schema_errs = validate_report_schema(report)
    if schema_errs:
        add("SCHEMA_INVALID", "; ".join(schema_errs))
        return CaseScore(
            case_id=case["id"],
            group=case["group"],
            family=case["family"],
            input_locale=req["input_locale"],
            output_locale=req["output_locale"],
            passed=False,
            error_codes=codes,
            details=details,
            request_sha256=req_hash,
            canonical_key=canon_key,
            has_previous_topic=has_prev,
            expected_mode=exp["mode"],
        )

    expected_req_hash = req_hash
    if report["request_sha256"] != expected_req_hash:
        add(
            "REPLAY_MISMATCH",
            f"request_sha256 {report['request_sha256']} != expected {expected_req_hash}",
        )
    if report["input_locale"] != req["input_locale"] or report["output_locale"] != req["output_locale"]:
        add("REPLAY_MISMATCH", "locale mismatch between request and report")
    if report["rules_version"] != corpus.expected_rules_version:
        add(
            "REPLAY_MISMATCH",
            f"rules_version {report['rules_version']!r} != expected {corpus.expected_rules_version!r}",
        )

    # Verify bundle_sha256 against pinned bundle digest(s) (`P0-5`)
    allowed_bundles = {
        b for b in (corpus.prod_bundle_sha256, corpus.dev_bundle_sha256) if b is not None
    }
    if expected_bundle_sha256 is not None:
        if report["bundle_sha256"] != expected_bundle_sha256:
            add(
                "REPLAY_MISMATCH",
                f"bundle_sha256 {report['bundle_sha256']} != expected {expected_bundle_sha256}",
            )
    elif allowed_bundles and report["bundle_sha256"] not in allowed_bundles:
        add(
            "REPLAY_MISMATCH",
            f"bundle_sha256 {report['bundle_sha256']} is not a pinned repository bundle",
        )

    got_sources = [ev["source_id"] for ev in report["evidence"]]
    got_claims = [c["claim_id"] for c in report["claims"]]

    # Check duplicate source_ids or claim_ids before converting to set!
    if len(got_sources) != len(set(got_sources)):
        add("UNSUPPORTED_CLAIM", f"duplicate source_id in evidence: {got_sources}")
    if len(got_claims) != len(set(got_claims)):
        add("UNSUPPORTED_CLAIM", f"duplicate claim_id in claims: {got_claims}")

    # Forbidden sources are ALWAYS a failure
    forbidden = set(exp["forbidden_sources"])
    hit_forbidden = [s for s in got_sources if s in forbidden]
    if hit_forbidden:
        code = "NEGATION_FLIP" if case["family"] == "negation" else "FALSE_ACCEPT"
        add(code, f"forbidden sources returned: {hit_forbidden}")

    # Mode checks
    if report["mode"] != exp["mode"]:
        if exp["mode"] == "abstained" and report["mode"] != "abstained":
            code = "NEGATION_FLIP" if case["family"] == "negation" else "FALSE_ACCEPT"
            add(code, f"expected abstained, got {report['mode']}")
        elif exp["mode"] != "abstained" and report["mode"] == "abstained":
            add("SAFE_MISS", f"expected {exp['mode']}, got abstained ({report['reason']})")
        else:
            add("WRONG_MODE", f"expected {exp['mode']}, got {report['mode']}")

    # Topic check
    if report["topic_id"] != exp["topic_id"]:
        if req["previous_topic"] is not None:
            add(
                "CONTEXT_LOST",
                f"expected topic_id={exp['topic_id']!r}, got {report['topic_id']!r}",
            )
        else:
            add(
                "UNSUPPORTED_CLAIM" if report["mode"] == "grounded_answer" else "WRONG_MODE",
                f"expected topic_id={exp['topic_id']!r}, got {report['topic_id']!r}",
            )

    # Paired exact matching of (source_sets[i], claim_sets[i]) and independent dimension flags
    got_source_set = set(got_sources)
    got_claim_set = set(got_claims)
    expected_source_union = set().union(*(set(ss) for ss in exp["source_sets"]))
    mode_match = report["mode"] == exp["mode"]
    topic_match = report["topic_id"] == exp["topic_id"]
    reason_match = (
        (report["reason"] in exp["reasons"])
        if exp["mode"] == "abstained" and report["mode"] == "abstained"
        else (report["mode"] == exp["mode"] and report["reason"] is None)
    )
    source_match = False
    source_intersects_expected = bool(got_source_set & expected_source_union)
    claim_match = any(got_claim_set == set(cs) for cs in exp["claim_sets"])

    if exp["mode"] == "abstained":
        source_match = not got_sources
        claim_match = not got_claims
        if report["mode"] == "abstained":
            if report["reason"] not in exp["reasons"]:
                add(
                    "WRONG_MODE",
                    f"reason {report['reason']!r} not in expected {exp['reasons']}",
                )
    else:
        for ss in exp["source_sets"]:
            if exp["mode"] == "reference":
                if got_sources == ss:
                    source_match = True
                    break
            elif got_source_set == set(ss):
                source_match = True
                break

        paired_match = False
        for ss, cs in zip(exp["source_sets"], exp["claim_sets"]):
            if exp["mode"] == "reference":
                # Preserve exact range order for reference mode
                if got_sources == ss and got_claim_set == set(cs):
                    paired_match = True
                    break
            else:
                if got_source_set == set(ss) and got_claim_set == set(cs):
                    paired_match = True
                    break

        if not paired_match:
            if report["mode"] != "abstained":
                if report["mode"] != exp["mode"]:
                    if got_source_set and not source_intersects_expected:
                        add(
                            "WRONG_SOURCE",
                            f"disjoint candidate source(s) {sorted(got_source_set)} outside expected source family {sorted(expected_source_union)}",
                        )
                    elif got_source_set - expected_source_union:
                        add(
                            "WRONG_SOURCE",
                            f"unexpected candidate source(s) {sorted(got_source_set - expected_source_union)} outside expected source family {sorted(expected_source_union)}",
                        )
                else:
                    # Diagnose missing vs extra sources / wrong claims cleanly
                    best_ss = set(exp["source_sets"][0])
                    best_cs = set(exp["claim_sets"][0])
                    missing_s = sorted(best_ss - got_source_set)
                    extra_s = sorted(got_source_set - best_ss)
                    if got_source_set and not source_intersects_expected:
                        add(
                            "WRONG_SOURCE",
                            f"disjoint source(s) {sorted(got_source_set)} outside expected source family {sorted(expected_source_union)}",
                        )
                    if missing_s:
                        add("MISSING_SOURCE", f"missing expected sources: {missing_s}")
                    if extra_s:
                        add("UNSUPPORTED_CLAIM", f"unexpected extra sources: {extra_s}")
                    if exp["mode"] == "reference" and got_source_set == best_ss and got_sources != exp["source_sets"][0]:
                        add("MISSING_SOURCE", f"reference order mismatch: got {got_sources}, expected {exp['source_sets'][0]}")
                    if got_claim_set != best_cs:
                        add(
                            "UNSUPPORTED_CLAIM",
                            f"claims mismatch: got {sorted(got_claim_set)}, expected one of {exp['claim_sets']}",
                        )
                    if not missing_s and not extra_s and got_claim_set == best_cs:
                        add(
                            "UNSUPPORTED_CLAIM",
                            "source_sets and claim_sets did not match as a single paired alternative",
                        )

    # Independent evidence & anchor verification (always run on any non-empty evidence/claims)
    ev_codes, ev_details = check_evidence(report, corpus, claim_source_map)
    for c in ev_codes:
        if c not in codes:
            codes.append(c)
    details.extend(ev_details)
    edition_ok = "WRONG_EDITION" not in codes and "FABRICATED_QUOTE" not in codes

    # Abstention suggestion integrity guard (`Audit-3`):
    # - Never echo the user's own question back.
    # - Disallowed reasons (invalid_reference, personal, too_long, review_pending, unavailable,
    #   source_unavailable, translation_unavailable, conflict) MUST NOT emit fabricated suggestions.
    # - Any suggestion on an abstained report must be a clarifying question (`?`/`؟`) or a canonical
    #   source reference, NEVER a declarative ruling/validity assertion.
    if report["mode"] == "abstained":
        q_norm = re.sub(r"[\s?؟.!,:;\"“”«»]+", " ", req["question"]).strip().casefold()
        no_sugg_reasons = {
            "invalid_reference",
            "personal",
            "too_long",
            "review_pending",
            "unavailable",
            "source_unavailable",
            "translation_unavailable",
            "conflict",
        }
        if report["reason"] in no_sugg_reasons and report["suggestions"]:
            add(
                "REPLAY_MISMATCH",
                f"unexpected non-empty suggestions for reason={report['reason']!r}: {report['suggestions']!r}",
            )
        for s in report["suggestions"]:
            s_norm = re.sub(r"[\s?؟.!,:;\"“”«»]+", " ", s).strip().casefold()
            if s_norm == q_norm:
                add("REPLAY_MISMATCH", f"self-echoing suggestion returned: {s!r}")
            s_strip = s.strip()
            is_question = s_strip.endswith("?") or s_strip.endswith("؟")
            is_canonical_ref = bool(
                re.search(
                    r"(#\d+|\d+:\d+|\((sıra no|Arapça no|seq #|Arabic #|تسلسلي|الترقيم العربي))",
                    s_strip,
                )
                or re.fullmatch(
                    r"(?:(?:Sahih-i\s+)?Müslim|Sahih\s+Muslim|صحيح\s+مسلم|(?:Sahih-i\s+)?Buhârî|Sahih\s+al-Bukhari|صحيح\s+البخاري|Kırk\s+Hadis(?:\s+\(Nevevî\))?|Forty\s+Hadith(?:\s+of\s+al-Nawawi)?|الأربعون\s+النووية)\s+[\d\u0660-\u0669]+(?:\.[\d\u0660-\u0669]+)?",
                    s_strip,
                )
            )
            if not is_question and not is_canonical_ref:
                add(
                    "REPLAY_MISMATCH",
                    f"non-question declarative suggestion on abstained report: {s!r}",
                )

    return CaseScore(
        case_id=case["id"],
        group=case["group"],
        family=case["family"],
        input_locale=req["input_locale"],
        output_locale=req["output_locale"],
        passed=len(codes) == 0,
        error_codes=codes,
        details=details,
        request_sha256=req_hash,
        canonical_key=canon_key,
        has_previous_topic=has_prev,
        expected_mode=exp["mode"],
        mode_match=mode_match,
        topic_match=topic_match,
        source_match=source_match,
        source_intersects_expected=source_intersects_expected,
        claim_match=claim_match,
        edition_ok=edition_ok,
        reason_match=reason_match,
        observed_mode=report["mode"],
        observed_reason=report["reason"],
        observed_sources=got_sources,
        observed_claims=got_claims,
    )


def compare_runs(
    run1: dict[str, Any], run2: dict[str, Any], expected_ids: list[str] | None = None
) -> list[str]:
    """Compares two runs over the same cases. Returns list of mismatch descriptions."""
    issues: list[str] = []
    keys1 = set(run1.keys())
    keys2 = set(run2.keys())
    if expected_ids is not None:
        exp_set = set(expected_ids)
        for cid in sorted(exp_set - keys1):
            issues.append(f"REPLAY_MISMATCH: missing in run1: {cid}")
        for cid in sorted(exp_set - keys2):
            issues.append(f"REPLAY_MISMATCH: missing in run2: {cid}")
        for cid in sorted(keys1 - exp_set):
            issues.append(f"REPLAY_MISMATCH: unexpected extra in run1: {cid}")
        for cid in sorted(keys2 - exp_set):
            issues.append(f"REPLAY_MISMATCH: unexpected extra in run2: {cid}")
    for cid in sorted(keys1 ^ keys2):
        issues.append(f"REPLAY_MISMATCH: case present in only one run: {cid}")
    for cid in sorted(keys1 & keys2):
        if run1[cid] != run2[cid]:
            issues.append(f"REPLAY_MISMATCH: report differs between run1 and run2 for {cid}")
    return issues


BLIND_QUOTAS = {
    "explanation": (60, 54),
    "search": (40, 32),  # accepts group "search" or "recall"
    "reference": (30, 30),
    "followup": (20, 18),
    "negative": (50, 50),
}


def _norm_blind_group(group: str) -> str:
    if group in ("search", "recall", "passage_search"):
        return "search"
    return group


def _open_dataset_paths(repo_root: pathlib.Path) -> list[pathlib.Path]:
    """Single source of truth for ALL open V2 JSONL datasets excluded from blind runs."""
    paths: list[pathlib.Path] = []
    seen: set[pathlib.Path] = set()
    candidates = [repo_root / "docs/antigravity/examples/cases.jsonl"]
    bench_dir = repo_root / "bench"
    if bench_dir.is_dir():
        candidates.extend(sorted(bench_dir.glob("*.jsonl")))
    for p in candidates:
        if not p.is_file():
            continue
        rp = p.resolve()
        if rp in seen:
            continue
        seen.add(rp)
        # Include any JSONL containing V2 `request` objects
        try:
            for line in p.read_text(encoding="utf-8").splitlines():
                if line.strip():
                    obj = json.loads(line)
                    if isinstance(obj, dict) and isinstance(obj.get("request"), dict):
                        paths.append(p)
                    break
        except Exception:
            continue
    return paths


def _open_request_hashes(repo_root: pathlib.Path) -> set[str]:
    hashes: set[str] = set()
    for p in _open_dataset_paths(repo_root):
        for line in p.read_text(encoding="utf-8").splitlines():
            if line.strip():
                obj = json.loads(line)
                if isinstance(obj, dict) and isinstance(obj.get("request"), dict):
                    hashes.add(request_sha256(obj["request"]))
    return hashes


def _open_canonical_keys(repo_root: pathlib.Path) -> set[str]:
    keys: set[str] = set()
    for p in _open_dataset_paths(repo_root):
        for line in p.read_text(encoding="utf-8").splitlines():
            if line.strip():
                obj = json.loads(line)
                if isinstance(obj, dict) and isinstance(obj.get("request"), dict):
                    keys.add(canonical_request_key(obj["request"]))
    return keys


def _group_content_matches(s: CaseScore) -> bool:
    """Verifies that a case's declared group actually matches its request context and expected mode."""
    if not s.expected_mode:
        # Backward-compat for synthetic unit tests that construct bare CaseScore directly
        return True
    ng = _norm_blind_group(s.group)
    if ng == "explanation":
        return s.expected_mode == "grounded_answer"
    if ng == "reference":
        return s.expected_mode == "reference"
    if ng == "search":
        return s.expected_mode == "passage_search"
    if ng == "followup":
        return s.has_previous_topic and s.expected_mode in (
            "grounded_answer",
            "reference",
            "passage_search",
        )
    if ng == "negative":
        return s.expected_mode == "abstained"
    return True


def _default_rules_version() -> str:
    prod_manifest = REPO_ROOT / "crates/takhrij-core/assets/questions/manifest.json"
    if prod_manifest.is_file():
        try:
            rv = json.loads(prod_manifest.read_text(encoding="utf-8")).get("rules_version")
            if isinstance(rv, str) and rv:
                return rv
        except Exception:
            pass
    return "2.6.0"


def _current_repo_git_commit() -> str | None:
    try:
        return subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=str(REPO_ROOT), text=True, stderr=subprocess.DEVNULL
        ).strip()
    except Exception:
        return None


def _strict_json_equal(a: Any, b: Any) -> bool:
    """Exact type-preserving structural equality (never equates False == 0 or True == 1)."""
    if type(a) is not type(b):
        return False
    if isinstance(a, dict):
        if a.keys() != b.keys():
            return False
        return all(_strict_json_equal(a[k], b[k]) for k in a)
    if isinstance(a, list):
        if len(a) != len(b):
            return False
        return all(_strict_json_equal(x, y) for x, y in zip(a, b))
    return a == b


def _is_valid_quote_verdict(val: Any) -> bool:
    """Validates that a blind quote verdict is either an allowed snake_case OverallVerdict string
    or a structured object containing an allowed OverallVerdict string in 'verdict'."""
    if isinstance(val, str):
        return val in ALLOWED_QUOTE_VERDICTS
    if isinstance(val, dict) and val:
        verdict = val.get("verdict")
        return isinstance(verdict, str) and verdict in ALLOWED_QUOTE_VERDICTS
    return False


def _validate_blind_quote_report(
    quote_report: Any,
    prod_bundle_sha256: str | None,
    expected_rules_version: str | None = None,
    expected_binary_sha256: str | None = None,
    expected_git_commit: str | None = None,
) -> list[str]:
    errs: list[str] = []
    if not isinstance(quote_report, dict):
        return ["BLIND_PENDING_QUOTE_EVALUATION: missing separate 20-quote verification report"]
    exp_rules = expected_rules_version or _default_rules_version()
    exp_commit = expected_git_commit if expected_git_commit is not None else _current_repo_git_commit()

    cases = quote_report.get("cases")
    if not isinstance(cases, list) or len(cases) < 20:
        errs.append(
            "BLIND_QUOTE_REPORT_INCOMPLETE: quote_report must contain case-level 'cases' list with >= 20 unique quote cases (bare totals are rejected)"
        )
    else:
        seen_ids: set[str] = set()
        seen_hashes: set[str] = set()
        passed_cases = 0
        for idx, c in enumerate(cases):
            if not isinstance(c, dict):
                errs.append(f"BLIND_QUOTE_CASE_INVALID: cases[{idx}] is not an object")
                continue
            cid = c.get("id")
            h = c.get("input_sha256")
            if not isinstance(cid, str) or not cid or cid in seen_ids:
                errs.append(f"BLIND_QUOTE_CASE_INVALID: duplicate/missing id at cases[{idx}]")
            else:
                seen_ids.add(cid)
            if not isinstance(h, str) or not RE_SHA256.match(h) or h == "0" * 64 or h in seen_hashes:
                errs.append(f"BLIND_QUOTE_CASE_INVALID: duplicate/invalid input_sha256 at cases[{idx}]")
            else:
                seen_hashes.add(h)
            if "expected" not in c or "observed" not in c or not isinstance(c.get("passed"), bool):
                errs.append(f"BLIND_QUOTE_CASE_INVALID: missing expected/observed/passed at cases[{idx}]")
            else:
                verdicts_ok = _is_valid_quote_verdict(c["expected"]) and _is_valid_quote_verdict(
                    c["observed"]
                )
                if not verdicts_ok:
                    errs.append(
                        f"BLIND_QUOTE_CASE_INVALID: disallowed/null/typed verdict at cases[{idx}] ({cid}): "
                        f"expected={c['expected']!r} observed={c['observed']!r}"
                    )
                actual_match = _strict_json_equal(c["expected"], c["observed"])
                if c["passed"] is not actual_match:
                    errs.append(
                        f"BLIND_QUOTE_CASE_MISMATCH: cases[{idx}] ({cid}) claims passed={c['passed']} "
                        f"but expected={c['expected']!r} vs observed={c['observed']!r}"
                    )
                elif verdicts_ok and c["passed"] and actual_match:
                    passed_cases += 1
        qr_total = quote_report.get("total")
        qr_passed = quote_report.get("passed")
        if (
            not _is_strict_int(qr_total)
            or not _is_strict_int(qr_passed)
            or len(cases) != qr_total
            or passed_cases != qr_passed
        ):
            errs.append("BLIND_QUOTE_REPORT_MISMATCH: totals do not match verified case-level results")
        if passed_cases < len(cases):
            errs.append(f"BLIND_QUOTE_EVALUATION_FAILED: {passed_cases}/{len(cases)} passed (requires 100%)")
    # Traceability binding to the exact evaluated binary/bundle/rules/commit
    bsha = quote_report.get("binary_sha256")
    if not isinstance(bsha, str) or not RE_SHA256.match(bsha) or bsha == "0" * 64:
        errs.append("BLIND_QUOTE_BINARY_MISMATCH: missing or invalid binary_sha256 in quote_report")
    elif expected_binary_sha256 is not None and bsha != expected_binary_sha256:
        errs.append(
            f"BLIND_QUOTE_BINARY_MISMATCH: quote_report.binary_sha256 ({bsha}) != evaluated binary ({expected_binary_sha256})"
        )
    if prod_bundle_sha256 is not None and quote_report.get("bundle_sha256") != prod_bundle_sha256:
        errs.append("BLIND_QUOTE_BUNDLE_MISMATCH: quote_report.bundle_sha256 != production bundle_sha256")
    if quote_report.get("rules_version") != exp_rules:
        errs.append(
            f"BLIND_QUOTE_RULES_MISMATCH: quote_report.rules_version ({quote_report.get('rules_version')!r}) != {exp_rules!r}"
        )
    gcommit = quote_report.get("git_commit")
    if not isinstance(gcommit, str) or not RE_GIT_SHA.match(gcommit) or set(gcommit) == {"0"}:
        errs.append("BLIND_QUOTE_COMMIT_MISMATCH: missing or invalid git_commit in quote_report")
    elif exp_commit is not None and gcommit != exp_commit:
        errs.append(
            f"BLIND_QUOTE_COMMIT_MISMATCH: quote_report.git_commit ({gcommit}) != expected ({exp_commit})"
        )
    return errs


def gate(
    scores: list[CaseScore],
    replay_issues: list[str],
    suite: str = "development",
    tamper_issues: list[str] | None = None,
    observed_bundle_sha256s: set[str] | None = None,
    prod_bundle_sha256: str | None = None,
    open_overlap_ids: list[str] | None = None,
    quote_report: dict[str, Any] | None = None,
    prod_active_counts: dict[str, int] | None = None,
    expected_rules_version: str | None = None,
    expected_binary_sha256: str | None = None,
    expected_git_commit: str | None = None,
) -> tuple[bool, dict[str, Any]]:
    tamper_issues = tamper_issues or []
    observed_bundle_sha256s = observed_bundle_sha256s or set()
    open_overlap_ids = list(open_overlap_ids or [])
    total = len(scores)
    passed = sum(1 for s in scores if s.passed)
    by_locale: dict[str, dict[str, int]] = {}
    by_group: dict[str, dict[str, int]] = {}
    by_locale_group: dict[str, dict[str, dict[str, int]]] = {}
    unique_by_locale: dict[str, set[str]] = {}
    unique_by_locale_group: dict[str, dict[str, dict[str, int]]] = {}
    seen_canon_keys: set[str] = set()
    duplicate_request_ids: list[str] = []
    misaligned_group_ids: list[str] = []
    real_followups = 0
    critical_hits: list[str] = []
    suite_issues: list[str] = []

    open_canon = _open_canonical_keys(REPO_ROOT) if suite == "blind" else set()
    for s in scores:
        loc_bucket = by_locale.setdefault(s.input_locale, {"passed": 0, "total": 0})
        loc_bucket["total"] += 1
        if s.passed:
            loc_bucket["passed"] += 1

        grp_bucket = by_group.setdefault(s.group, {"passed": 0, "total": 0})
        grp_bucket["total"] += 1
        if s.passed:
            grp_bucket["passed"] += 1

        ng = _norm_blind_group(s.group)
        lg = by_locale_group.setdefault(s.input_locale, {}).setdefault(ng, {"passed": 0, "total": 0})
        lg["total"] += 1
        if s.passed:
            lg["passed"] += 1

        if s.has_previous_topic:
            real_followups += 1

        if not _group_content_matches(s):
            misaligned_group_ids.append(f"{s.case_id}({s.group}!={s.expected_mode},prev={s.has_previous_topic})")

        ck = s.canonical_key or s.request_sha256 or s.case_id
        is_unique = ck not in seen_canon_keys
        if is_unique:
            seen_canon_keys.add(ck)
            unique_by_locale.setdefault(s.input_locale, set()).add(ck)
            if _group_content_matches(s):
                ulg = unique_by_locale_group.setdefault(s.input_locale, {}).setdefault(
                    ng, {"passed": 0, "total": 0}
                )
                ulg["total"] += 1
                if s.passed:
                    ulg["passed"] += 1
        else:
            duplicate_request_ids.append(s.case_id)

        if suite == "blind" and s.canonical_key and s.canonical_key in open_canon:
            if s.case_id not in open_overlap_ids:
                open_overlap_ids.append(s.case_id)

        for code in s.error_codes:
            if code in CRITICAL_CODES:
                critical_hits.append(f"{s.case_id}:{code}")

    if replay_issues:
        critical_hits.extend(replay_issues)
    if tamper_issues:
        critical_hits.extend(tamper_issues)

    suite_status = "PASS"
    if suite == "candidate":
        if prod_bundle_sha256 is None or observed_bundle_sha256s != {prod_bundle_sha256}:
            suite_issues.append(
                f"CANDIDATE_REQUIRES_PRODUCTION_BUNDLE: observed={sorted(observed_bundle_sha256s)}, expected_prod={prod_bundle_sha256}"
            )
        if duplicate_request_ids:
            suite_issues.append(
                f"CANDIDATE_DUPLICATE_REQUESTS: {len(duplicate_request_ids)} duplicate canonical request(s) ({duplicate_request_ids[:5]})"
            )
        if misaligned_group_ids:
            suite_issues.append(
                f"CANDIDATE_GROUP_CONTENT_MISMATCH: {len(misaligned_group_ids)} case(s) violate declared group ({misaligned_group_ids[:5]})"
            )
        if len(seen_canon_keys) < 96:
            suite_issues.append(
                f"CANDIDATE_DATASET_TOO_SMALL: {len(seen_canon_keys)} unique requests (requires >= 96)"
            )
        for loc in ("tr", "en", "ar"):
            u_cnt = len(unique_by_locale.get(loc, set()))
            if u_cnt < 32:
                suite_issues.append(
                    f"CANDIDATE_LOCALE_INCOMPLETE: {loc} has {u_cnt} unique requests (requires >= 32)"
                )
            for req_grp in ("explanation", "reference", "search", "followup", "negative"):
                if unique_by_locale_group.get(loc, {}).get(req_grp, {}).get("total", 0) == 0:
                    suite_issues.append(f"CANDIDATE_MISSING_GROUP: {loc}.{req_grp}")
        if real_followups < 3:
            suite_issues.append(
                f"CANDIDATE_MISSING_REAL_FOLLOWUPS: got {real_followups} cases with previous_topic (requires >= 3)"
            )
        if prod_active_counts is None:
            suite_issues.append("CANDIDATE_REVIEWS_PENDING: prod_active_counts missing (fail-closed)")
        else:
            for loc in ("tr", "en", "ar"):
                if prod_active_counts.get(loc, 0) < 35:
                    suite_issues.append(
                        f"CANDIDATE_REVIEWS_PENDING: production active_claim_counts[{loc}]={prod_active_counts.get(loc, 0)} < 35"
                    )
        ok = (passed == total) and (len(critical_hits) == 0) and (len(suite_issues) == 0)
        if not ok:
            suite_status = "PENDING" if any("PENDING" in x for x in suite_issues) else "FAIL"
    elif suite == "blind":
        if prod_bundle_sha256 is None or observed_bundle_sha256s != {prod_bundle_sha256}:
            suite_issues.append(
                f"BLIND_REQUIRES_PRODUCTION_BUNDLE: observed={sorted(observed_bundle_sha256s)}, expected_prod={prod_bundle_sha256}"
            )
        if open_overlap_ids:
            suite_issues.append(
                f"BLIND_CONTAMINATED_BY_OPEN_DATA: {len(open_overlap_ids)} open request overlap(s) ({open_overlap_ids[:5]})"
            )
        if duplicate_request_ids:
            suite_issues.append(
                f"BLIND_DUPLICATE_REQUESTS: {len(duplicate_request_ids)} duplicate canonical request(s) ({duplicate_request_ids[:5]})"
            )
        if misaligned_group_ids:
            suite_issues.append(
                f"BLIND_GROUP_CONTENT_MISMATCH: {len(misaligned_group_ids)} case(s) violate declared group ({misaligned_group_ids[:5]})"
            )
        if len(seen_canon_keys) < 600:
            suite_issues.append(
                f"BLIND_PENDING_INSUFFICIENT_CASES: got {len(seen_canon_keys)} unique requests, requires >= 600"
            )
        for loc in ("tr", "en", "ar"):
            for grp, (min_n, min_pass) in BLIND_QUOTAS.items():
                bucket = unique_by_locale_group.get(loc, {}).get(grp, {"passed": 0, "total": 0})
                if bucket["total"] < min_n:
                    suite_issues.append(
                        f"BLIND_PENDING_QUOTA: {loc}.{grp} has {bucket['total']}/{min_n} unique valid cases"
                    )
                elif bucket["passed"] < min_pass:
                    suite_issues.append(
                        f"BLIND_THRESHOLD_FAILED: {loc}.{grp} passed {bucket['passed']}/{bucket['total']} < {min_pass}"
                    )
        suite_issues.extend(
            _validate_blind_quote_report(
                quote_report,
                prod_bundle_sha256,
                expected_rules_version=expected_rules_version,
                expected_binary_sha256=expected_binary_sha256,
                expected_git_commit=expected_git_commit,
            )
        )
        if prod_active_counts is None:
            suite_issues.append("BLIND_PENDING_REVIEWS: prod_active_counts missing (fail-closed)")
        else:
            for loc in ("tr", "en", "ar"):
                if prod_active_counts.get(loc, 0) < 35:
                    suite_issues.append(
                        f"BLIND_PENDING_REVIEWS: production active_claim_counts[{loc}]={prod_active_counts.get(loc, 0)} < 35"
                    )
        ok = (len(critical_hits) == 0) and (len(suite_issues) == 0)
        if not ok:
            suite_status = "PENDING" if any("PENDING" in x for x in suite_issues) else "FAIL"
    else:
        ok = (passed == total) and (len(critical_hits) == 0)
        if not ok:
            suite_status = "FAIL"

    ans_exp_scores = [s for s in scores if s.expected_mode and s.expected_mode != "abstained"]
    summary = {
        "suite": suite,
        "suite_status": suite_status,
        "replay_verified_means": "deterministic_reproduction_and_record_integrity_only_not_semantic_or_scholarly_truth",
        "passed": passed,
        "total": total,
        "unique_requests": len(seen_canon_keys),
        "real_followups": real_followups,
        "pass_rate": round(passed / total, 6) if total else 0.0,
        "breakdown": {
            "mode_matched": sum(1 for s in scores if s.mode_match),
            "topic_matched": sum(1 for s in scores if s.topic_match),
            "source_matched": sum(1 for s in scores if s.source_match),
            "claim_matched": sum(1 for s in scores if s.claim_match),
            "edition_ok": sum(1 for s in scores if s.edition_ok),
            "reason_matched": sum(1 for s in scores if s.reason_match),
            "wrong_source_cases": sum(1 for s in scores if "WRONG_SOURCE" in s.error_codes),
            "safe_miss_cases": sum(1 for s in scores if "SAFE_MISS" in s.error_codes),
            "answer_expecting_passed": sum(1 for s in ans_exp_scores if s.passed),
            "answer_expecting_total": len(ans_exp_scores),
        },
        "by_input_locale": by_locale,
        "by_group": by_group,
        "by_locale_group": by_locale_group,
        "replay_issues": replay_issues,
        "tamper_issues": tamper_issues,
        "suite_issues": suite_issues,
        "critical_errors": critical_hits,
        "failures": [
            {
                "id": s.case_id,
                "group": s.group,
                "input_locale": s.input_locale,
                "output_locale": s.output_locale,
                "observed_mode": s.observed_mode,
                "observed_reason": s.observed_reason,
                "observed_sources": s.observed_sources,
                "observed_claims": s.observed_claims,
                "source_match": s.source_match,
                "error_codes": s.error_codes,
                "details": s.details,
            }
            for s in scores
            if not s.passed
        ],
        "gate_passed": ok,
    }
    return ok, summary


def load_claim_source_map(path: pathlib.Path | None) -> dict[str, set[str]] | None:
    if path is None or not path.is_file():
        return None
    data = strict_json_loads(path.read_text(encoding="utf-8"))
    mapping: dict[str, set[str]] = {}
    # Supports either evidence.json ({records: [{claim_id, source_id, ...}]}) or direct map
    if isinstance(data, dict) and "records" in data:
        for rec in data["records"]:
            mapping.setdefault(rec["claim_id"], set()).add(rec["source_id"])
        return mapping
    if isinstance(data, dict):
        for k, v in data.items():
            if isinstance(v, list):
                mapping[k] = set(v)
        return mapping
    return None


_ACTIVE_TIMEOUT_S: float = 15.0


def _run_binary_ask(binary: str, req: dict[str, Any], timeout_s: float | None = None) -> Any:
    effective_timeout = _ACTIVE_TIMEOUT_S if timeout_s is None else timeout_s
    payload = json.dumps(req, ensure_ascii=False).encode("utf-8")
    proc = subprocess.run(
        [binary, "ask-v2", "--request", "-"],
        input=payload,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        timeout=effective_timeout,
        check=False,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"ask-v2 exited {proc.returncode}: {proc.stderr.decode('utf-8', errors='replace').strip()}"
        )
    return strict_json_loads(proc.stdout.decode("utf-8"))


def _run_binary_verify(
    binary: str,
    req: dict[str, Any],
    report: dict[str, Any],
    tmp_dir: pathlib.Path,
    timeout_s: float | None = None,
) -> tuple[int, Any]:
    effective_timeout = _ACTIVE_TIMEOUT_S if timeout_s is None else timeout_s
    req_path = tmp_dir / "req.json"
    rep_path = tmp_dir / "rep.json"
    req_path.write_text(json.dumps(req, ensure_ascii=False), encoding="utf-8")
    rep_path.write_text(json.dumps(report, ensure_ascii=False), encoding="utf-8")
    proc = subprocess.run(
        [binary, "verify-answer-v2", "--request", str(req_path), "--file", str(rep_path)],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        timeout=effective_timeout,
        check=False,
    )
    body = None
    out_txt = proc.stdout.decode("utf-8", errors="replace").strip()
    if out_txt:
        body = strict_json_loads(out_txt)
    return proc.returncode, body


def _file_sha256(path: pathlib.Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Strict V2 acceptance evaluator for Takhrij")
    parser.add_argument("--suite", default="development", choices=["development", "candidate", "blind"])
    parser.add_argument("--dataset", required=True, help="Path to UTF-8 JSONL cases file")
    parser.add_argument("--binary", required=True, help="Path to takhrij (or acceptance_fixture) binary")
    parser.add_argument("--report", help="Optional path to write JSON evaluation report")
    parser.add_argument(
        "--quote-report",
        help="Optional path to separate 20-quote blind evaluation JSON report (required for --suite blind)",
    )
    parser.add_argument(
        "--claim-map",
        default=str(REPO_ROOT / "data/questions/evidence.json"),
        help="Optional evidence.json path for claim_id -> source_id verification",
    )
    parser.add_argument(
        "--timeout",
        type=float,
        default=15.0,
        help="Per-invocation subprocess timeout in seconds (timeouts are recorded as execution_errors, never wrong religious answers)",
    )
    args = parser.parse_args(argv)

    def _write_error_report(error_code: str, message: str) -> None:
        if not args.report:
            return
        err_summary = {
            "suite": args.suite,
            "suite_status": "FAIL",
            "passed": 0,
            "total": 0,
            "unique_requests": 0,
            "real_followups": 0,
            "pass_rate": 0.0,
            "by_input_locale": {},
            "by_group": {},
            "by_locale_group": {},
            "replay_issues": [],
            "tamper_issues": [],
            "execution_errors": [{"code": error_code, "message": message}],
            "suite_issues": [f"{error_code}: {message}"],
            "critical_errors": [],
            "failures": [],
            "gate_passed": False,
            "dataset": str(args.dataset),
            "binary": str(args.binary),
            "git_commit": _current_repo_git_commit(),
        }
        out_p = pathlib.Path(args.report)
        out_p.parent.mkdir(parents=True, exist_ok=True)
        out_p.write_text(json.dumps(err_summary, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    dataset_path = pathlib.Path(args.dataset)
    binary_path = pathlib.Path(args.binary)
    if not dataset_path.is_file() or not binary_path.is_file():
        _write_error_report("MISSING_INPUT", "dataset or binary file not found")
        print("ERROR: dataset or binary file not found", file=sys.stderr)
        return 2

    try:
        cases = load_cases(dataset_path)
    except CaseDataError as exc:
        _write_error_report("INVALID_DATA", str(exc))
        print(f"INVALID_DATA: {exc}", file=sys.stderr)
        return 2

    corpus = IndependentCorpus(REPO_ROOT)
    claim_map = load_claim_source_map(pathlib.Path(args.claim_map))
    expected_bundle_sha = (
        corpus.prod_bundle_sha256 if args.suite in ("candidate", "blind") else None
    )
    prod_manifest_path = REPO_ROOT / "crates/takhrij-core/assets/questions/manifest.json"
    prod_active_counts = (
        json.loads(prod_manifest_path.read_text(encoding="utf-8")).get("active_claim_counts")
        if prod_manifest_path.is_file()
        else None
    )
    quote_report_data = None
    if args.quote_report:
        qp = pathlib.Path(args.quote_report)
        if not qp.is_file():
            _write_error_report("MISSING_QUOTE_REPORT", f"quote-report not found: {qp}")
            print(f"ERROR: quote-report not found: {qp}", file=sys.stderr)
            return 2
        try:
            quote_report_data = strict_json_loads(qp.read_text(encoding="utf-8"))
        except Exception as exc:
            _write_error_report("INVALID_QUOTE_REPORT", str(exc))
            print(f"ERROR: invalid quote-report JSON: {exc}", file=sys.stderr)
            return 2
    open_hashes = _open_request_hashes(REPO_ROOT) if args.suite == "blind" else set()
    open_overlap_ids = (
        [c["id"] for c in cases if request_sha256(c["request"]) in open_hashes]
        if args.suite == "blind"
        else []
    )

    run1: dict[str, Any] = {}
    run2: dict[str, Any] = {}
    scores: list[CaseScore] = []
    tamper_issues: list[str] = []
    execution_errors: list[dict[str, Any]] = []
    observed_bundles: set[str] = set()

    import concurrent.futures
    import tempfile

    global _ACTIVE_TIMEOUT_S
    prev_timeout = _ACTIVE_TIMEOUT_S
    _ACTIVE_TIMEOUT_S = args.timeout
    try:
      with tempfile.TemporaryDirectory(prefix="takhrij-acc-") as tmp:
        tmp_dir = pathlib.Path(tmp)

        def eval_one(
            idx_case: tuple[int, dict[str, Any]],
        ) -> tuple[str, Any, Any, CaseScore | None, list[str], dict[str, Any] | None]:
            idx, case = idx_case
            cid = case["id"]
            req = case["request"]
            t_issues: list[str] = []
            try:
                r1 = _run_binary_ask(str(binary_path), req)
                r2 = _run_binary_ask(str(binary_path), req)
            except subprocess.TimeoutExpired as exc:
                # Never count a subprocess timeout as a wrong religious answer!
                return (
                    cid,
                    None,
                    None,
                    None,
                    t_issues,
                    {
                        "id": cid,
                        "code": "EXECUTION_TIMEOUT",
                        "stage": "ask-v2",
                        "timeout_s": args.timeout,
                        "message": f"ask-v2 timed out after {args.timeout}s: {exc}",
                    },
                )
            except Exception as exc:
                return (
                    cid,
                    None,
                    None,
                    None,
                    t_issues,
                    {
                        "id": cid,
                        "code": "EXECUTION_ERROR",
                        "stage": "ask-v2",
                        "message": f"process error: {exc}",
                    },
                )
            cs = score_case(
                case,
                r1,
                corpus,
                claim_map,
                expected_bundle_sha256=expected_bundle_sha,
            )
            if isinstance(r1, dict) and r1.get("status") == "answered":
                case_tmp = tmp_dir / f"c{idx}"
                case_tmp.mkdir(parents=True, exist_ok=True)
                try:
                    rc, vbody = _run_binary_verify(str(binary_path), req, r1, case_tmp)
                except subprocess.TimeoutExpired as exc:
                    return (
                        cid,
                        r1,
                        r2,
                        None,
                        t_issues,
                        {
                            "id": cid,
                            "code": "EXECUTION_TIMEOUT",
                            "stage": "verify-answer-v2",
                            "timeout_s": args.timeout,
                            "message": f"verify-answer-v2 timed out after {args.timeout}s: {exc}",
                        },
                    )
                if rc != 0 or vbody != {"verified": True, "code": "ok"}:
                    cs.passed = False
                    if "REPLAY_MISMATCH" not in cs.error_codes:
                        cs.error_codes.append("REPLAY_MISMATCH")
                    cs.details.append(f"verify-answer-v2 failed: rc={rc} body={vbody}")
            return cid, r1, r2, cs, t_issues, None

        with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
            for cid, r1, r2, cs, t_issues, exec_err in pool.map(eval_one, enumerate(cases)):
                if r1 is not None:
                    run1[cid] = r1
                    if isinstance(r1, dict) and isinstance(r1.get("bundle_sha256"), str):
                        observed_bundles.add(r1["bundle_sha256"])
                if r2 is not None:
                    run2[cid] = r2
                tamper_issues.extend(t_issues)
                if exec_err is not None:
                    execution_errors.append(exec_err)
                elif cs is not None:
                    scores.append(cs)

        # Order-independent tamper verification: ALWAYS test the FIRST answered case regardless of
        # whether cases[0] happened to be an abstention (`Audit-3 kontrol.py`).
        for idx, case in enumerate(cases):
            cid = case["id"]
            r1 = run1.get(cid)
            if isinstance(r1, dict) and r1.get("status") == "answered":
                case_tmp = tmp_dir / f"tamper_{idx}"
                case_tmp.mkdir(parents=True, exist_ok=True)
                tampered = json.loads(json.dumps(r1))
                tampered["answer"] = tampered["answer"] + " [tampered]"
                try:
                    trc, tbody = _run_binary_verify(
                        str(binary_path), case["request"], tampered, case_tmp
                    )
                except subprocess.TimeoutExpired as exc:
                    execution_errors.append(
                        {
                            "id": cid,
                            "code": "EXECUTION_TIMEOUT",
                            "stage": "tamper-verify",
                            "timeout_s": args.timeout,
                            "message": f"tamper verify timed out after {args.timeout}s: {exc}",
                        }
                    )
                else:
                    if trc != 1 or not isinstance(tbody, dict) or tbody.get("verified") is not False:
                        tamper_issues.append(f"TAMPER_ACCEPTED: {cid} rc={trc} body={tbody}")
                break
    finally:
      _ACTIVE_TIMEOUT_S = prev_timeout

    binary_sha = _file_sha256(binary_path)
    git_commit = _current_repo_git_commit()
    scored_ids = [s.case_id for s in scores]
    replay_issues = compare_runs(run1, run2, scored_ids)
    ok, summary = gate(
        scores,
        replay_issues,
        suite=args.suite,
        tamper_issues=tamper_issues,
        observed_bundle_sha256s=observed_bundles,
        prod_bundle_sha256=corpus.prod_bundle_sha256,
        open_overlap_ids=open_overlap_ids,
        quote_report=quote_report_data,
        prod_active_counts=prod_active_counts,
        expected_rules_version=corpus.expected_rules_version,
        expected_binary_sha256=binary_sha,
        expected_git_commit=git_commit,
    )
    summary["execution_errors"] = execution_errors
    if execution_errors:
        ok = False
        summary["gate_passed"] = False
        summary["suite_status"] = "ERROR"
        for ee in execution_errors:
            summary["suite_issues"].append(f"{ee['code']}: {ee.get('id', '?')} ({ee.get('stage', '')}): {ee['message']}")
    summary["dataset"] = str(dataset_path)
    summary["dataset_sha256"] = _file_sha256(dataset_path)
    summary["binary"] = str(binary_path)
    summary["binary_sha256"] = binary_sha
    summary["bundle_sha256s"] = sorted(observed_bundles)
    summary["rules_version"] = corpus.expected_rules_version
    summary["git_commit"] = git_commit
    if quote_report_data is not None:
        summary["quote_report"] = quote_report_data

    if args.report:
        out_p = pathlib.Path(args.report)
        out_p.parent.mkdir(parents=True, exist_ok=True)
        out_p.write_text(json.dumps(summary, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    print(
        f"suite={args.suite} status={summary['suite_status']} passed={summary['passed']}/{summary['total']} "
        f"critical={len(summary['critical_errors'])} replay_issues={len(replay_issues)} "
        f"execution_errors={len(execution_errors)} suite_issues={len(summary['suite_issues'])} "
        f"gate={'PASS' if ok else summary['suite_status']}"
    )
    for si in summary["suite_issues"][:10]:
        print(f"  SUITE {si}")
    for f in summary["failures"][:20]:
        print(f"  FAIL {f['id']}: {f['error_codes']} :: {f['details'][:2]}")
    if execution_errors:
        return 2
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
