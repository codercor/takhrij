#!/usr/bin/env python3
"""Deterministic validator and compiler for Takhrij V2 canonical question bundles.

Compiles data/questions/ into:
  - Production bundle:  crates/takhrij-core/assets/questions/
      (strictly rejects synthetic dev reviews; unreviewed claims remain review_pending)
  - Dev fixture bundle: crates/takhrij-cli/tests/fixtures/dev-questions-bundle/
      (ONLY compiled for dev/CI acceptance_fixture example binary; NEVER shipped
       in production takhrij binaries, crates.io package, WASM, or offline HTML)

Supports --check mode for CI drift verification.
"""

from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import pathlib
import re
import sys
import unicodedata
from typing import Any

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO_ROOT / "bench"))

from run_acceptance import IndependentCorpus, strict_json_loads  # noqa: E402

DATA_DIR = REPO_ROOT / "data/questions"
PROD_OUT_DIR = REPO_ROOT / "crates/takhrij-core/assets/questions"
DEV_OUT_DIR = REPO_ROOT / "crates/takhrij-cli/tests/fixtures/dev-questions-bundle"

RULES_VERSION = "2.7.0"
BUNDLE_VERSION = "2.7.0"
VALID_LOCALES = ("tr", "en", "ar")
RE_ID = re.compile(r"^[a-z0-9][a-z0-9-]*(\.[a-z0-9][a-z0-9-]*)?$")
RE_CLAIM_ID = re.compile(r"^[a-z0-9][a-z0-9-]*\.[a-z_]+\.[0-9]{2,}$")
RE_SHA256 = re.compile(r"^[0-9a-f]{64}$")
RE_ISO_DATE = re.compile(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$")
ALLOWED_RIGHTS_REVIEWS = {
    "APPROVED_VERBATIM_CC_BY_3_0",
    "APPROVED_PUBLIC_DOMAIN",
    "PENDING_COMMERCIAL_CLEARANCE",
}
ALLOWED_DIST_TARGETS = {"cli", "mcp", "wasm", "offline-html", "extension"}
REQUIRED_DIST_TARGETS = {"cli", "mcp", "wasm", "offline-html"}
VALID_REVIEW_STATUSES = {"draft", "approved", "revoked", "rejected", "suspended"}
ALLOWED_HISTORY_KEYS = {"at", "status", "reason", "actor", "reviewer", "note"}


def sha256_bytes(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def sha256_str(s: str) -> str:
    return sha256_bytes(s.encode("utf-8"))


def canonical_bytes(obj: Any) -> bytes:
    return (
        json.dumps(obj, ensure_ascii=False, sort_keys=True, separators=(",", ":")) + "\n"
    ).encode("utf-8")


def compute_claim_arabic_digest(
    claim: dict[str, Any],
    ar_rec: dict[str, Any],
    edition: dict[str, Any],
    claim_scopes: list[str],
    claim_edges: list[tuple[str, str, str]],
    claim_scope: dict[str, Any] | None = None,
) -> str:
    scopes_str = ",".join(sorted(claim_scopes))
    edges_str = ",".join(f"{r}:{f}->{t}" for r, f, t in sorted(claim_edges))
    scope_suffix = (
        f"|scope={json.dumps(claim_scope, ensure_ascii=False, sort_keys=True, separators=(',', ':'))}"
        if claim_scope is not None
        else ""
    )
    return sha256_str(
        f"v2|{claim['claim_id']}|{claim['topic_id']}|{claim['kind']}"
        f"|scopes={scopes_str}|edges={edges_str}"
        f"|{ar_rec['evidence_id']}|{ar_rec['source_id']}|{ar_rec['edition_id']}"
        f"|ver={edition['version']}|{ar_rec['record_sha256']}"
        f"|{ar_rec['start_byte']}:{ar_rec['end_byte']}|{ar_rec['anchor']}"
        f"{scope_suffix}"
    )


def compute_routing_lexicon_digest(
    claim: dict[str, Any],
    claim_scopes: list[str],
    loc_topics: dict[str, Any],
) -> str:
    """Cryptographically binds localized topic/scope routing labels, examples, and aliases into the
    locale review hash so swapping or mutating routing aliases or suggestions immediately invalidates
    affected claim approvals."""
    nodes = sorted({claim["topic_id"], *claim_scopes})
    parts: list[str] = []
    for nid in nodes:
        tinfo = loc_topics.get(nid)
        if isinstance(tinfo, dict):
            label = str(tinfo.get("label", ""))
            example = str(tinfo.get("example", ""))
            aliases = sorted(str(a) for a in tinfo.get("aliases", []))
            parts.append(f"{nid}={label}|{example}|" + "\x1f".join(aliases))
        else:
            parts.append(f"{nid}=MISSING")
    return sha256_str("\x1e".join(parts))


def compute_claim_locale_digest(
    claim: dict[str, Any],
    locale: str,
    ar_sha: str | None,
    text: str,
    loc_topics: dict[str, Any] | None = None,
    claim_scopes: list[str] | None = None,
) -> str:
    lex_sha = (
        compute_routing_lexicon_digest(claim, claim_scopes or [], loc_topics)
        if loc_topics is not None
        else ""
    )
    return sha256_str(
        f"v3|{claim['claim_id']}|{claim['topic_id']}|{claim['kind']}|{locale}"
        f"|ar={ar_sha or ''}|lex={lex_sha}|{text}"
    )


def _parse_pinned_raw_hashes_from_licenses(licenses_text: str) -> dict[str, str]:
    """Parses markdown table rows in DATA_LICENSES.md into an exact path -> SHA-256 mapping
    so swapped digests between distinct files/collections are always caught."""
    mapping: dict[str, str] = {}
    for line in licenses_text.splitlines():
        if not line.startswith("|"):
            continue
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if len(cells) < 5:
            continue
        loc_cell = cells[1]
        sha_cell = cells[4]
        sha_m = re.search(r"`([0-9a-f]{64})`", sha_cell)
        if not sha_m:
            continue
        digest = sha_m.group(1)
        for path_m in re.finditer(r"`([^`]+)`", loc_cell):
            mapping[path_m.group(1)] = digest
    return mapping


EXPECTED_EDITION_LAYOUT: dict[tuple[str, str], tuple[str, str, int, str, str]] = {
    # (collection, locale) -> (canonical_edition_id, kind, column, packed_asset, raw_file)
    ("quran", "ar"): (
        "quran.ar.tanzil.1.1",
        "primary_arabic",
        2,
        "crates/takhrij-core/assets/quran.tsv.zlib",
        "data/quran/quran-uthmani.txt",
    ),
    ("quran", "en"): (
        "quran.en.pickthall.1",
        "translation",
        3,
        "crates/takhrij-core/assets/quran.tsv.zlib",
        "data/quran/en.pickthall.txt",
    ),
    ("quran", "tr"): (
        "quran.tr.yazir.1",
        "translation",
        4,
        "crates/takhrij-core/assets/quran.tsv.zlib",
        "data/quran/tr.yazir.txt",
    ),
    ("bukhari", "ar"): (
        "hadith.bukhari.ar.fawaz.1",
        "primary_arabic",
        3,
        "crates/takhrij-core/assets/sahih_hadith.tsv.zlib",
        "data/hadith/ara-bukhari.min.json",
    ),
    ("muslim", "ar"): (
        "hadith.muslim.ar.fawaz.1",
        "primary_arabic",
        3,
        "crates/takhrij-core/assets/sahih_hadith.tsv.zlib",
        "data/hadith/ara-muslim.min.json",
    ),
    ("nawawi40", "ar"): (
        "hadith.nawawi40.ar.fawaz.1",
        "primary_arabic",
        3,
        "crates/takhrij-core/assets/sahih_hadith.tsv.zlib",
        "data/hadith/ara-nawawi.min.json",
    ),
}


def validate_editions(
    editions: dict[str, Any], distribution_profile: str = "non_commercial"
) -> dict[str, dict[str, Any]]:
    licenses_text = (REPO_ROOT / "DATA_LICENSES.md").read_text(encoding="utf-8")
    pinned_by_path = _parse_pinned_raw_hashes_from_licenses(licenses_text)
    editions_by_id: dict[str, dict[str, Any]] = {}
    seen_slots: set[tuple[str, str]] = set()
    for ed in editions.get("editions", []):
        eid = ed.get("edition_id")
        if not isinstance(eid, str) or not eid:
            raise ValueError(f"invalid edition_id: {eid!r}")
        if eid in editions_by_id:
            raise ValueError(f"duplicate edition_id: {eid}")

        # Verify work/collection, locale, canonical edition_id, kind, column, packed_asset, and raw_file layout consistency
        coll = ed.get("collection")
        loc = ed.get("locale")
        kind = ed.get("kind")
        col = ed.get("column")
        packed_rel = ed.get("packed_asset")
        raw_rel = ed.get("raw_file")
        slot = (str(coll), str(loc))
        layout = EXPECTED_EDITION_LAYOUT.get(slot)
        if layout is None:
            raise ValueError(f"edition {eid} has unsupported (collection, locale): ({coll!r}, {loc!r})")
        if slot in seen_slots:
            raise ValueError(f"duplicate edition for (collection, locale): {slot}")
        seen_slots.add(slot)
        exp_eid, exp_kind, exp_col, exp_packed, exp_raw = layout
        if eid != exp_eid:
            raise ValueError(
                f"edition {eid} canonical edition_id mismatch for {slot}: expected {exp_eid!r}"
            )
        if kind != exp_kind:
            raise ValueError(f"edition {eid} kind mismatch: expected {exp_kind!r}, got {kind!r}")
        if not isinstance(col, int) or isinstance(col, bool) or col != exp_col:
            raise ValueError(
                f"edition {eid} column mismatch for ({coll}, {loc}): expected {exp_col}, got {col!r}"
            )
        if packed_rel != exp_packed:
            raise ValueError(
                f"edition {eid} packed_asset mismatch: expected {exp_packed!r}, got {packed_rel!r}"
            )
        if raw_rel != exp_raw:
            raise ValueError(
                f"edition {eid} raw_file mismatch: expected {exp_raw!r}, got {raw_rel!r}"
            )

        # Verify actual packed asset SHA-256 on disk
        packed_sha = ed.get("packed_sha256")
        if not isinstance(packed_rel, str) or not isinstance(packed_sha, str) or not RE_SHA256.match(packed_sha):
            raise ValueError(f"edition {eid} has invalid packed_asset/packed_sha256")
        packed_path = REPO_ROOT / packed_rel
        if not packed_path.is_file():
            raise ValueError(f"edition {eid} packed_asset missing on disk: {packed_rel}")
        actual_packed = sha256_bytes(packed_path.read_bytes())
        if actual_packed != packed_sha:
            raise ValueError(
                f"edition {eid} packed_sha256 mismatch: expected {packed_sha}, got {actual_packed}"
            )

        # Verify raw file SHA-256 on disk OR path-specific pinned upstream digest in DATA_LICENSES.md
        raw_sha = ed.get("raw_sha256")
        if not isinstance(raw_rel, str) or not isinstance(raw_sha, str) or not RE_SHA256.match(raw_sha):
            raise ValueError(f"edition {eid} has invalid raw_file/raw_sha256")
        raw_path = REPO_ROOT / raw_rel
        if raw_path.is_file():
            actual_raw = sha256_bytes(raw_path.read_bytes())
            if actual_raw != raw_sha:
                raise ValueError(
                    f"edition {eid} raw_sha256 mismatch for {raw_rel}: expected {raw_sha}, got {actual_raw}"
                )
        else:
            pinned_expected = pinned_by_path.get(raw_rel)
            if pinned_expected is None or pinned_expected != raw_sha:
                raise ValueError(
                    f"edition {eid} raw_sha256 mismatch for archived {raw_rel}: expected pinned {pinned_expected}, got {raw_sha}"
                )

        # Verify rights_review status and distribution_targets
        rights = ed.get("rights_review")
        if rights not in ALLOWED_RIGHTS_REVIEWS:
            raise ValueError(f"edition {eid} has disallowed rights_review: {rights!r}")
        if ed.get("kind") == "primary_arabic" and not str(rights).startswith("APPROVED_"):
            raise ValueError(f"primary_arabic edition {eid} must have APPROVED_* rights_review, got {rights!r}")
        if distribution_profile == "commercial" and rights == "PENDING_COMMERCIAL_CLEARANCE":
            raise ValueError(
                f"edition {eid} is PENDING_COMMERCIAL_CLEARANCE and cannot be built for commercial distribution"
            )

        targets = ed.get("distribution_targets")
        if (
            not isinstance(targets, list)
            or not targets
            or not all(isinstance(t, str) and t in ALLOWED_DIST_TARGETS for t in targets)
        ):
            raise ValueError(f"edition {eid} has invalid or empty distribution_targets: {targets!r}")
        missing_targets = REQUIRED_DIST_TARGETS - set(targets)
        if missing_targets:
            raise ValueError(f"edition {eid} missing required distribution_targets: {sorted(missing_targets)}")

        editions_by_id[eid] = ed
    if not editions_by_id:
        raise ValueError("editions.json contains no editions")
    missing_slots = set(EXPECTED_EDITION_LAYOUT.keys()) - seen_slots
    if missing_slots:
        missing_ids = sorted(EXPECTED_EDITION_LAYOUT[s][0] for s in missing_slots)
        raise ValueError(f"editions.json missing mandatory canonical editions: {missing_ids}")
    return editions_by_id


def validate_graph(
    graph: dict[str, Any],
    evidence_by_id: dict[str, dict[str, Any]],
    primary_ar_by_claim: dict[str, dict[str, Any]],
) -> tuple[dict[str, Any], dict[str, Any], dict[str, Any], dict[str, list[str]], dict[str, list[tuple[str, str, str]]]]:
    topics_by_id: dict[str, Any] = {}
    for t in graph["topics"]:
        tid = t["topic_id"]
        if not RE_ID.match(tid) or "." in tid:
            raise ValueError(f"invalid top-level topic_id: {tid!r}")
        if tid in topics_by_id:
            raise ValueError(f"duplicate topic_id: {tid!r}")
        topics_by_id[tid] = t

    claims_by_id: dict[str, Any] = {}
    claims_by_topic: dict[str, list[dict[str, Any]]] = {}
    for c in graph["claims"]:
        cid = c["claim_id"]
        tid = c["topic_id"]
        if not RE_CLAIM_ID.match(cid):
            raise ValueError(f"invalid claim_id: {cid!r}")
        if cid in claims_by_id:
            raise ValueError(f"duplicate claim_id: {cid!r}")
        if tid not in topics_by_id:
            raise ValueError(f"claim {cid} references unknown topic {tid!r}")
        claims_by_id[cid] = c
        claims_by_topic.setdefault(tid, []).append(c)

    scopes_by_id: dict[str, Any] = {}
    scopes_by_claim: dict[str, list[str]] = {}
    for sc in graph["scopes"]:
        sid = sc["topic_id"]
        parent = sc["parent"]
        if not RE_ID.match(sid) or "." not in sid:
            raise ValueError(f"invalid scope topic_id: {sid!r}")
        if sid in scopes_by_id or sid in topics_by_id:
            raise ValueError(f"duplicate scope id: {sid!r}")
        if parent not in topics_by_id:
            raise ValueError(f"scope {sid} references unknown parent {parent!r}")
        if not sc["claim_ids"]:
            raise ValueError(f"scope {sid} has empty claim_ids")
        parent_claim_ids = {c["claim_id"] for c in claims_by_topic.get(parent, [])}
        allowed_sources = set(sc["sources"])
        allowed_kinds = set(sc["kinds"])
        for cid in sc["claim_ids"]:
            if cid not in parent_claim_ids:
                raise ValueError(f"scope {sid} allows claim {cid} outside parent {parent}")
            c = claims_by_id[cid]
            if c["source_id"] not in allowed_sources:
                raise ValueError(f"scope {sid} claim {cid} source {c['source_id']} not in scope.sources")
            if allowed_kinds and c["kind"] not in allowed_kinds:
                raise ValueError(f"scope {sid} claim {cid} kind {c['kind']} not in scope.kinds")
            scopes_by_claim.setdefault(cid, []).append(sid)
        scopes_by_id[sid] = sc

    # Authoritative edge type, domain, completeness, contradiction, and acyclicity checks
    seen_edges: set[tuple[str, str, str]] = set()
    parent_map: dict[str, str] = {}
    allows_map: dict[str, set[str]] = {}
    supports_map: dict[str, set[str]] = {}
    requires_adj: dict[str, set[str]] = {}
    exception_to_map: dict[str, set[str]] = {}
    conflicts_pairs: set[tuple[str, str]] = set()
    edges_by_claim: dict[str, list[tuple[str, str, str]]] = {}

    for e in graph["edges"]:
        rel = e["relation"]
        frm = e["from"]
        to = e["to"]
        key = (rel, frm, to)
        if key in seen_edges:
            raise ValueError(f"duplicate edge: {key}")
        seen_edges.add(key)

        if rel == "parent":
            if frm not in scopes_by_id or to not in topics_by_id:
                raise ValueError(f"invalid parent edge {frm} -> {to}")
            if frm in parent_map:
                raise ValueError(f"scope {frm} has multiple parent edges")
            if scopes_by_id[frm]["parent"] != to:
                raise ValueError(f"parent edge {frm} -> {to} disagrees with scope.parent")
            parent_map[frm] = to
        elif rel == "allows":
            if (frm not in topics_by_id and frm not in scopes_by_id) or to not in claims_by_id:
                raise ValueError(f"invalid allows edge {frm} -> {to}")
            # Strictly forbid cross-topic unrelated allows edges (`faiz -> giybet.prohibition.01`)
            target_topic = claims_by_id[to]["topic_id"]
            if frm in topics_by_id:
                if target_topic != frm:
                    raise ValueError(
                        f"unrelated allows edge: topic {frm} cannot allow claim {to} (belongs to {target_topic})"
                    )
            else:
                if scopes_by_id[frm]["parent"] != target_topic or to not in scopes_by_id[frm]["claim_ids"]:
                    raise ValueError(
                        f"unrelated allows edge: scope {frm} cannot allow claim {to}"
                    )
            allows_map.setdefault(frm, set()).add(to)
            edges_by_claim.setdefault(to, []).append(key)
        elif rel == "supports":
            if frm not in evidence_by_id or to not in claims_by_id:
                raise ValueError(f"invalid supports edge {frm} -> {to}")
            # Strictly forbid unrelated cross-claim support edges (`ev.giybet... -> faiz.prohibition.01`)
            ev_rec = evidence_by_id[frm]
            if ev_rec["claim_id"] != to or ev_rec["source_id"] != claims_by_id[to]["source_id"]:
                raise ValueError(
                    f"unrelated supports edge: evidence {frm} (claim={ev_rec['claim_id']}, source={ev_rec['source_id']}) cannot support claim {to}"
                )
            supports_map.setdefault(to, set()).add(frm)
            edges_by_claim.setdefault(to, []).append(key)
        elif rel == "requires":
            if frm not in claims_by_id or to not in claims_by_id or frm == to:
                raise ValueError(f"invalid requires edge {frm} -> {to}")
            requires_adj.setdefault(frm, set()).add(to)
            edges_by_claim.setdefault(frm, []).append(key)
            edges_by_claim.setdefault(to, []).append(key)
        elif rel == "exception_to":
            if frm not in claims_by_id or to not in claims_by_id or frm == to:
                raise ValueError(f"invalid exception_to edge {frm} -> {to}")
            src_claim = claims_by_id[frm]
            dst_claim = claims_by_id[to]
            if src_claim["kind"] != "exception":
                raise ValueError(f"exception_to edge {frm} -> {to} must originate from kind=exception")
            if dst_claim["kind"] not in ("duty", "prohibition"):
                raise ValueError(
                    f"exception_to edge {frm} -> {to} must target a duty/prohibition claim, got {dst_claim['kind']}"
                )
            if src_claim["topic_id"].split(".")[0] != dst_claim["topic_id"].split(".")[0]:
                raise ValueError(
                    f"cross-topic exception_to edge {frm} ({src_claim['topic_id']}) -> {to} ({dst_claim['topic_id']})"
                )
            exception_to_map.setdefault(frm, set()).add(to)
            edges_by_claim.setdefault(frm, []).append(key)
            edges_by_claim.setdefault(to, []).append(key)
        elif rel == "conflicts_with":
            if frm not in claims_by_id or to not in claims_by_id or not (frm < to):
                raise ValueError(f"invalid conflicts_with edge {frm} -> {to} (must satisfy from < to)")
            conflicts_pairs.add((frm, to))
            edges_by_claim.setdefault(frm, []).append(key)
            edges_by_claim.setdefault(to, []).append(key)
        else:
            raise ValueError(f"unknown edge relation: {rel!r}")

    # Mandatory completeness: every scope must have parent + exact allows edges
    for sid, sc in scopes_by_id.items():
        if parent_map.get(sid) != sc["parent"]:
            raise ValueError(f"scope {sid} missing authoritative parent edge -> {sc['parent']}")
        expected_allowed = set(sc["claim_ids"])
        actual_allowed = allows_map.get(sid, set())
        if actual_allowed != expected_allowed:
            raise ValueError(
                f"scope {sid} allows edges mismatch: got {sorted(actual_allowed)}, expected {sorted(expected_allowed)}"
            )

    # Mandatory completeness: every topic allows its claims, every primary_arabic has supports,
    # and every exception claim in a topic with a duty/prohibition has at least one exception_to edge!
    for cid, c in claims_by_id.items():
        tid = c["topic_id"]
        if cid not in allows_map.get(tid, set()):
            raise ValueError(f"claim {cid} missing authoritative allows edge from topic {tid}")
        ar_rec = primary_ar_by_claim.get(cid)
        if ar_rec is not None:
            if ar_rec["source_id"] != c["source_id"]:
                raise ValueError(f"claim {cid} source_id {c['source_id']} != primary_arabic {ar_rec['source_id']}")
            if ar_rec["evidence_id"] not in supports_map.get(cid, set()):
                raise ValueError(
                    f"claim {cid} missing authoritative supports edge from {ar_rec['evidence_id']}"
                )
        if c["kind"] == "exception":
            sibling_rules = [
                sc["claim_id"]
                for sc in claims_by_topic.get(tid, [])
                if sc["kind"] in ("duty", "prohibition")
            ]
            if sibling_rules and not exception_to_map.get(cid):
                raise ValueError(
                    f"exception claim {cid} in topic {tid} missing mandatory exception_to edge -> {sibling_rules}"
                )

    # Reject direct contradiction between requires and conflicts_with
    for frm, targets in requires_adj.items():
        for to in targets:
            pair = (frm, to) if frm < to else (to, frm)
            if pair in conflicts_pairs:
                raise ValueError(f"contradictory requires + conflicts_with between {frm} and {to}")

    # Detect cycles in requires graph
    visiting: set[str] = set()
    visited: set[str] = set()

    def dfs(node: str) -> None:
        if node in visiting:
            raise ValueError(f"cycle detected in requires graph at {node}")
        if node in visited:
            return
        visiting.add(node)
        for nxt in sorted(requires_adj.get(node, ())):
            dfs(nxt)
        visiting.remove(node)
        visited.add(node)

    for node in sorted(requires_adj):
        dfs(node)

    return topics_by_id, scopes_by_id, claims_by_id, scopes_by_claim, edges_by_claim


def validate_evidence(
    evidence: dict[str, Any], editions_by_id: dict[str, Any], corpus: IndependentCorpus
) -> tuple[dict[str, dict[str, Any]], dict[str, dict[str, Any]]]:
    evidence_by_id: dict[str, dict[str, Any]] = {}
    primary_ar_by_claim: dict[str, dict[str, Any]] = {}
    for rec in evidence["records"]:
        eid = rec["evidence_id"]
        if eid in evidence_by_id:
            raise ValueError(f"duplicate evidence_id: {eid}")
        evidence_by_id[eid] = rec
        ed_id = rec["edition_id"]
        if ed_id not in editions_by_id:
            raise ValueError(f"evidence {eid} references unknown edition {ed_id}")
        sid = rec["source_id"]
        loc = rec["locale"]
        if loc == "ar":
            full_text, err = corpus.lookup_arabic(sid, ed_id)
        else:
            full_text, err = corpus.lookup_translation(sid, loc, ed_id)
        if err is not None or full_text is None:
            raise ValueError(f"evidence {eid} failed corpus lookup ({sid}, {ed_id}): {err}")
        if sha256_str(full_text) != rec["record_sha256"]:
            raise ValueError(f"evidence {eid} record_sha256 mismatch for {sid}")
        raw_bytes = full_text.encode("utf-8")
        sb = rec["start_byte"]
        eb = rec["end_byte"]
        if not (isinstance(sb, int) and isinstance(eb, int) and 0 <= sb < eb <= len(raw_bytes)):
            raise ValueError(f"evidence {eid} invalid byte range [{sb}, {eb})")
        # Ensure UTF-8 character boundaries
        raw_bytes[:sb].decode("utf-8")
        sliced = raw_bytes[sb:eb].decode("utf-8")
        raw_bytes[eb:].decode("utf-8")
        if sliced != rec["anchor"]:
            raise ValueError(f"evidence {eid} byte slice does not match anchor text")
        if rec["role"] == "primary_arabic":
            primary_ar_by_claim[rec["claim_id"]] = rec
    return evidence_by_id, primary_ar_by_claim


def canonical_actor_id(val: Any) -> str | None:
    """Returns canonical NFC casefolded reviewer/author ID, rejecting leading/trailing
    whitespace, embedded control chars, or IDs shorter than 3 chars."""
    if not isinstance(val, str):
        return None
    if val != val.strip() or len(val) < 3:
        return None
    if any(unicodedata.category(ch).startswith("C") for ch in val):
        return None
    return unicodedata.normalize("NFC", val).casefold()


def parse_review_date(val: Any) -> datetime.datetime | None:
    """Strictly validates real calendar ISO-8601 dates (rejecting e.g. 2026-02-31)."""
    if not isinstance(val, str):
        return None
    if RE_ISO_DATE.match(val):
        try:
            d = datetime.date.fromisoformat(val)
            return datetime.datetime(d.year, d.month, d.day, tzinfo=datetime.timezone.utc)
        except ValueError:
            return None
    try:
        dt = datetime.datetime.fromisoformat(val.replace("Z", "+00:00"))
        if dt.tzinfo is None:
            dt = dt.replace(tzinfo=datetime.timezone.utc)
        return dt.astimezone(datetime.timezone.utc)
    except ValueError:
        return None


def canonical_record_id(val: Any) -> str | None:
    """Validates an explicit documented review record_id (non-empty stripped string >= 3 chars, no control chars)."""
    if not isinstance(val, str):
        return None
    if val != val.strip() or len(val) < 3:
        return None
    if any(unicodedata.category(ch).startswith("C") for ch in val):
        return None
    return val


def _resolve_latest_approved_review(
    records: list[dict[str, Any]],
    expected_role: str,
    expected_sha: str,
    dev_fixture: bool,
) -> tuple[bool, str | None]:
    """Determines effective approval chronologically across ALL records and ALL history lists
    for an object_id (order-independent), rejecting missing/malformed record_ids, unknown/wrong-case/
    whitespace/missing statuses, malformed history events, invalid dates, non-canonical reviewer IDs,
    array-order or older-record history revocation masking, and simultaneous conflicting statuses."""
    dated_events: list[tuple[datetime.datetime, dict[str, Any]]] = []
    all_history_events: list[tuple[datetime.datetime, str]] = []
    seen_rids: set[str] = set()

    for rec in records:
        if not isinstance(rec, dict):
            return False, None
        if not dev_fixture and rec.get("synthetic_dev_fixture"):
            return False, None
        rid = canonical_record_id(rec.get("record_id"))
        if rid is None or rid in seen_rids:
            return False, None
        seen_rids.add(rid)
        status = rec.get("status")
        if not isinstance(status, str) or status not in VALID_REVIEW_STATUSES:
            return False, None
        history = rec.get("history", [])
        if not isinstance(history, list):
            return False, None
        for item in history:
            if not isinstance(item, dict):
                return False, None
            if "status" not in item or not set(item.keys()).issubset(ALLOWED_HISTORY_KEYS):
                # Missing status or unknown decision keys (e.g. {'decision': 'revoked'}) fail closed!
                return False, None
            h_status = item.get("status")
            if not isinstance(h_status, str) or h_status not in VALID_REVIEW_STATUSES:
                # None, uppercase, trailing-whitespace, or unknown status fails closed!
                return False, None
            h_dt = parse_review_date(item.get("at"))
            if h_dt is None:
                # Invalid/missing date in any history entry fails closed!
                return False, None
            all_history_events.append((h_dt, h_status))
        reviewed_at = rec.get("reviewed_at")
        if status == "draft" and reviewed_at is None:
            continue
        dt = parse_review_date(reviewed_at)
        if dt is None:
            # Invalid/impossible date on any review event fails closed!
            return False, None
        dated_events.append((dt, rec))

    if not dated_events:
        return False, None

    latest_dt = max(dt for dt, _ in dated_events)
    latest_recs = [rec for dt, rec in dated_events if dt == latest_dt]

    # Any non-approved event (revoked, rejected, suspended, or draft) in ANY record's history
    # at or after latest_dt invalidates approval!
    for h_dt, h_status in all_history_events:
        if h_status != "approved" and h_dt >= latest_dt:
            return False, None

    # Fail closed if ANY event at the latest timestamp is non-approved or contradictory
    statuses = {r.get("status") for r in latest_recs}
    if statuses != {"approved"}:
        return False, None
    shas = {r.get("content_sha256") for r in latest_recs}
    if shas != {expected_sha}:
        return False, None

    # Validate every latest approved record (role, canonical actor IDs, reason)
    chosen_reviewer_canon: str | None = None
    for rev in latest_recs:
        if rev.get("role") != expected_role:
            return False, None
        reviewer_c = canonical_actor_id(rev.get("reviewer"))
        author_c = canonical_actor_id(rev.get("author"))
        if reviewer_c is None or author_c is None or reviewer_c == author_c:
            return False, None
        reason = rev.get("reason")
        if not isinstance(reason, str) or len(reason.strip()) < 8:
            return False, None
        if chosen_reviewer_canon is None:
            chosen_reviewer_canon = reviewer_c
        elif chosen_reviewer_canon != reviewer_c:
            # Simultaneous conflicting approved records from different reviewers fail closed
            return False, None

    return True, chosen_reviewer_canon


VALID_CLAIM_SCOPE_RELATIONS = {
    "advice",
    "definition",
    "description",
    "duty",
    "evidence",
    "exception",
    "joint_duty",
    "joint_evidence",
    "joint_prohibition",
    "prayer",
    "prohibition",
    "purpose",
}
VALID_CLAIM_SCOPE_ACTORS = {
    "anyone",
    "general_person",
    "traveler_or_ill",
    "universal_all",
    "unspecified",
}
VALID_CLAIM_SCOPE_POLARITIES = {"affirmative", "interrogative", "negated"}
VALID_CLAIM_SCOPE_QUANTIFIERS = {"existential", "universal", "unspecified"}
VALID_CLAIM_SCOPE_CONDITIONS = {"hardship_or_necessity", "illness_or_travel", "none", "unspecified"}
VALID_CLAIM_SCOPE_EXCEPTIONS = {
    "necessity_harm_avoidance",
    "sick_or_traveler_fasting",
    "unspecified",
}


def validate_claim_scopes(
    claim_scopes_doc: dict[str, Any],
    graph: dict[str, Any],
    claims_by_id: dict[str, dict[str, Any]],
    scopes_by_claim: dict[str, list[str]],
    evidence: dict[str, Any],
    primary_ar_by_claim: dict[str, dict[str, Any]],
) -> tuple[list[dict[str, Any]], dict[str, dict[str, Any]]]:
    if claim_scopes_doc.get("schema_version") != 2:
        raise ValueError("claim-scopes.json schema_version must be 2")
    if claim_scopes_doc.get("scope_version") != RULES_VERSION:
        raise ValueError(
            f"claim-scopes.json scope_version {claim_scopes_doc.get('scope_version')!r} != RULES_VERSION {RULES_VERSION!r}"
        )
    records = claim_scopes_doc.get("records")
    if not isinstance(records, list) or not records:
        raise ValueError("claim-scopes.json records must be a non-empty list")

    ev_by_claim: dict[str, list[dict[str, Any]]] = {}
    for ev in evidence["records"]:
        ev_by_claim.setdefault(ev["claim_id"], []).append(ev)

    pilot_claims = {
        c["claim_id"]
        for c in graph["claims"]
        if c["topic_id"] in set(graph["pilot_topics"])
    }
    by_id: dict[str, dict[str, Any]] = {}
    prev_cid = ""
    for rec in records:
        cid = rec.get("claim_id", "")
        if cid not in claims_by_id:
            raise ValueError(f"claim-scopes.json unknown claim_id: {cid!r}")
        if cid <= prev_cid:
            raise ValueError(f"claim-scopes.json must be strictly sorted with unique claim_id ({cid!r})")
        prev_cid = cid
        claim = claims_by_id[cid]
        if rec.get("topic_id") != claim["topic_id"]:
            raise ValueError(f"claim_scope {cid} topic_id mismatch")
        if rec.get("kind") != claim["kind"]:
            raise ValueError(f"claim_scope {cid} kind mismatch")
        if rec.get("source_id") != claim["source_id"]:
            raise ValueError(f"claim_scope {cid} source_id mismatch")
        if rec.get("scope_version") != RULES_VERSION:
            raise ValueError(f"claim_scope {cid} scope_version mismatch")
        expected_subs = sorted(scopes_by_claim.get(cid, []))
        if rec.get("sub_scopes") != expected_subs:
            raise ValueError(f"claim_scope {cid} sub_scopes mismatch: {rec.get('sub_scopes')} != {expected_subs}")

        ar_rec = primary_ar_by_claim.get(cid)
        if ar_rec is None:
            raise ValueError(f"claim_scope {cid} missing primary Arabic evidence")
        if rec.get("primary_arabic_edition_id") != ar_rec["edition_id"]:
            raise ValueError(f"claim_scope {cid} primary_arabic_edition_id mismatch")
        if rec.get("primary_arabic_record_sha256") != ar_rec["record_sha256"]:
            raise ValueError(f"claim_scope {cid} primary_arabic_record_sha256 mismatch")
        if rec.get("primary_arabic_span") != {
            "start_byte": ar_rec["start_byte"],
            "end_byte": ar_rec["end_byte"],
        }:
            raise ValueError(f"claim_scope {cid} primary_arabic_span mismatch")

        claim_evs = ev_by_claim.get(cid, [])
        expected_eds = sorted({e["edition_id"] for e in claim_evs})
        if rec.get("allowed_edition_ids") != expected_eds:
            raise ValueError(f"claim_scope {cid} allowed_edition_ids mismatch")
        expected_tr_links = [
            {
                "edition_id": e["edition_id"],
                "end_byte": e["end_byte"],
                "locale": e["locale"],
                "record_sha256": e["record_sha256"],
                "start_byte": e["start_byte"],
            }
            for e in sorted(claim_evs, key=lambda x: (x["locale"], x["edition_id"], x["evidence_id"]))
            if e["role"] != "primary_arabic"
        ]
        if rec.get("translation_links") != expected_tr_links:
            raise ValueError(f"claim_scope {cid} translation_links mismatch")

        rels = set(rec.get("allowed_relations", []))
        if not rels or not rels.issubset(VALID_CLAIM_SCOPE_RELATIONS) or claim["kind"] not in rels:
            raise ValueError(f"claim_scope {cid} invalid allowed_relations: {rels}")
        actors = set(rec.get("allowed_actors", []))
        if not actors or not actors.issubset(VALID_CLAIM_SCOPE_ACTORS):
            raise ValueError(f"claim_scope {cid} invalid allowed_actors: {actors}")
        pols = set(rec.get("allowed_polarities", []))
        if not pols or not pols.issubset(VALID_CLAIM_SCOPE_POLARITIES):
            raise ValueError(f"claim_scope {cid} invalid allowed_polarities: {pols}")
        quants = set(rec.get("allowed_quantifiers", []))
        if not quants or not quants.issubset(VALID_CLAIM_SCOPE_QUANTIFIERS):
            raise ValueError(f"claim_scope {cid} invalid allowed_quantifiers: {quants}")
        conds = set(rec.get("allowed_conditions", []))
        if not conds or not conds.issubset(VALID_CLAIM_SCOPE_CONDITIONS):
            raise ValueError(f"claim_scope {cid} invalid allowed_conditions: {conds}")
        excs = set(rec.get("allowed_exceptions", []))
        if not excs or not excs.issubset(VALID_CLAIM_SCOPE_EXCEPTIONS):
            raise ValueError(f"claim_scope {cid} invalid allowed_exceptions: {excs}")

        targets = rec.get("allowed_targets", [])
        if not isinstance(targets, list) or not targets:
            raise ValueError(f"claim_scope {cid} missing allowed_targets")
        for tgt in targets:
            if not isinstance(tgt, dict) or (
                "base_topic_action" not in tgt and "joint_topic_actions" not in tgt
            ):
                raise ValueError(f"claim_scope {cid} unsupported action target in claim_scope: {tgt!r}")

        req_ids = rec.get("required_claim_ids", [])
        if cid not in req_ids or any(r not in claims_by_id for r in req_ids):
            raise ValueError(f"claim_scope {cid} invalid required_claim_ids: {req_ids}")
        comp_excs = rec.get("companion_exception_ids", [])
        for ec in comp_excs:
            if ec not in claims_by_id or claims_by_id[ec]["kind"] != "exception":
                raise ValueError(f"claim_scope {cid} invalid companion_exception_id: {ec}")

        rejected = set(rec.get("rejected_request_kinds", []))
        for must_reject in ("personal_ruling", "meta_speech_act", "nominalized_ruling"):
            if must_reject not in rejected:
                raise ValueError(f"claim_scope {cid} must reject {must_reject}")

        by_id[cid] = rec

    if set(by_id.keys()) != pilot_claims:
        missing = sorted(pilot_claims - set(by_id.keys()))
        extra = sorted(set(by_id.keys()) - pilot_claims)
        raise ValueError(f"claim-scopes.json coverage mismatch: missing={missing}, extra={extra}")

    return records, by_id


def compile_bundle_files(
    dev_fixture: bool, distribution_profile: str = "non_commercial"
) -> dict[str, bytes]:
    corpus = IndependentCorpus(REPO_ROOT)
    graph = strict_json_loads((DATA_DIR / "graph.json").read_text(encoding="utf-8"))
    editions = strict_json_loads((DATA_DIR / "editions.json").read_text(encoding="utf-8"))
    evidence = strict_json_loads((DATA_DIR / "evidence.json").read_text(encoding="utf-8"))
    claim_scopes_doc = strict_json_loads((DATA_DIR / "claim-scopes.json").read_text(encoding="utf-8"))
    reviews = strict_json_loads((DATA_DIR / "reviews/status.json").read_text(encoding="utf-8"))

    editions_by_id = validate_editions(editions, distribution_profile=distribution_profile)
    evidence_by_id, primary_ar_by_claim = validate_evidence(evidence, editions_by_id, corpus)
    topics_by_id, scopes_by_id, claims_by_id, scopes_by_claim, edges_by_claim = validate_graph(
        graph, evidence_by_id, primary_ar_by_claim
    )
    validated_claim_scopes, claim_scopes_by_id = validate_claim_scopes(
        claim_scopes_doc,
        graph,
        claims_by_id,
        scopes_by_claim,
        evidence,
        primary_ar_by_claim,
    )

    locales_raw: dict[str, Any] = {}
    for loc in VALID_LOCALES:
        data = strict_json_loads((DATA_DIR / f"locales/{loc}.json").read_text(encoding="utf-8"))
        if data.get("locale") != loc:
            raise ValueError(f"locales/{loc}.json locale mismatch")
        locales_raw[loc] = data

    # Build chronological multi-record review index (enforce explicit unique documented record_id on every record)
    reviews_by_object: dict[str, list[dict[str, Any]]] = {}
    seen_record_ids: set[str] = set()
    for r in reviews["records"]:
        if not isinstance(r, dict):
            raise ValueError("production reviews/status.json contains non-object record")
        if r.get("synthetic_dev_fixture"):
            raise ValueError("production reviews/status.json MUST NOT contain synthetic_dev_fixture records!")
        rid = canonical_record_id(r.get("record_id"))
        if rid is None or rid in seen_record_ids:
            raise ValueError(f"missing, invalid, or duplicate production review record_id: {r.get('record_id')!r}")
        seen_record_ids.add(rid)
        reviews_by_object.setdefault(r["object_id"], []).append(r)

    if dev_fixture:
        dev_rev = strict_json_loads((DATA_DIR / "dev-fixture/reviews.json").read_text(encoding="utf-8"))
        if dev_rev.get("synthetic_dev_fixture") is not True:
            raise ValueError("dev-fixture/reviews.json must explicitly set synthetic_dev_fixture=true")
        for r in dev_rev["records"]:
            if not isinstance(r, dict):
                raise ValueError("dev-fixture/reviews.json contains non-object record")
            if r.get("synthetic_dev_fixture") is not True:
                raise ValueError(f"dev-fixture record {r.get('object_id')!r} must set synthetic_dev_fixture=true")
            rid = canonical_record_id(r.get("record_id"))
            if rid is None or rid in seen_record_ids:
                raise ValueError(f"missing, invalid, or duplicate dev review record_id: {r.get('record_id')!r}")
            seen_record_ids.add(rid)
            reviews_by_object.setdefault(r["object_id"], []).append(r)

    # Evaluate active approved claims per locale
    compiled_locales: dict[str, Any] = {}
    active_counts: dict[str, int] = {}

    for loc in VALID_LOCALES:
        loc_data = locales_raw[loc]
        approved_claims: dict[str, str] = {}
        draft_claim_ids: list[str] = []

        for claim in graph["claims"]:
            cid = claim["claim_id"]
            ar_rec = primary_ar_by_claim.get(cid)
            txt = loc_data["claims"].get(cid)
            if ar_rec is None or not txt:
                draft_claim_ids.append(cid)
                continue

            ar_edition = editions_by_id[ar_rec["edition_id"]]
            ar_sha = compute_claim_arabic_digest(
                claim,
                ar_rec,
                ar_edition,
                scopes_by_claim.get(cid, []),
                edges_by_claim.get(cid, []),
                claim_scope=claim_scopes_by_id.get(cid),
            )
            txt_sha = compute_claim_locale_digest(
                claim,
                loc,
                ar_sha,
                txt,
                loc_topics=loc_data["topics"],
                claim_scopes=scopes_by_claim.get(cid, []),
            )

            ar_ok, ar_reviewer = _resolve_latest_approved_review(
                reviews_by_object.get(f"{cid}:arabic_anchor", []),
                "scholar",
                ar_sha,
                dev_fixture,
            )
            loc_ok, loc_reviewer = _resolve_latest_approved_review(
                reviews_by_object.get(f"{cid}:{loc}", []),
                "linguist",
                txt_sha,
                dev_fixture,
            )
            distinct_reviewers = (
                ar_reviewer is not None
                and loc_reviewer is not None
                and ar_reviewer != loc_reviewer
            )

            if ar_ok and loc_ok and distinct_reviewers:
                approved_claims[cid] = txt
            else:
                draft_claim_ids.append(cid)

        active_counts[loc] = len(approved_claims)
        compiled_locales[loc] = {
            "approved_claims": approved_claims,
            "draft_claim_ids": sorted(draft_claim_ids),
            "topics": loc_data["topics"],
        }

    # In production mode, assert zero synthetic approvals leaked
    if not dev_fixture:
        for loc, cnt in active_counts.items():
            if cnt != 0:
                for cid in compiled_locales[loc]["approved_claims"]:
                    for rec in reviews_by_object.get(f"{cid}:{loc}", []):
                        assert not rec.get("synthetic_dev_fixture")

    primary_arabic_compact = {
        cid: {
            "anchor": rec["anchor"],
            "edition_id": rec["edition_id"],
            "end_byte": rec["end_byte"],
            "evidence_id": rec["evidence_id"],
            "record_sha256": rec["record_sha256"],
            "source_id": rec["source_id"],
            "start_byte": rec["start_byte"],
        }
        for cid, rec in sorted(primary_ar_by_claim.items())
    }

    graph["claim_scopes"] = validated_claim_scopes
    bundle_kind = "dev_fixture" if dev_fixture else "production"
    bundle_obj = {
        "bundle_kind": bundle_kind,
        "claim_scopes": validated_claim_scopes,
        "claims": graph["claims"],
        "edges": graph["edges"],
        "editions": editions["editions"],
        "locales": compiled_locales,
        "pilot_topics": graph["pilot_topics"],
        "primary_arabic_evidence": primary_arabic_compact,
        "rules_version": RULES_VERSION,
        "schema_version": 2,
        "scopes": graph["scopes"],
        "topics": graph["topics"],
    }

    files: dict[str, bytes] = {
        "bundle.json": canonical_bytes(bundle_obj),
        "editions.json": canonical_bytes(editions),
        "graph.json": canonical_bytes(graph),
    }

    # Deterministic manifest listing all payload files sorted by UTF-8 byte order (excluding itself)
    manifest_entries = []
    for rel_path in sorted(files.keys(), key=lambda s: s.encode("utf-8")):
        raw = files[rel_path]
        manifest_entries.append(
            {
                "bytes": len(raw),
                "path": rel_path,
                "sha256": sha256_bytes(raw),
            }
        )

    manifest_obj = {
        "active_claim_counts": active_counts,
        "bundle_kind": bundle_kind,
        "bundle_version": BUNDLE_VERSION,
        "files": manifest_entries,
        "locales": list(VALID_LOCALES),
        "rules_version": RULES_VERSION,
        "schema_version": 2,
    }
    files["manifest.json"] = canonical_bytes(manifest_obj)
    return files


def write_or_check(out_dir: pathlib.Path, files: dict[str, bytes], check: bool, label: str) -> bool:
    manifest_sha = sha256_bytes(files["manifest.json"])
    if check:
        if not out_dir.is_dir():
            print(f"CHECK FAIL [{label}]: missing directory {out_dir}", file=sys.stderr)
            return False
        actual_files = {p.name for p in out_dir.iterdir() if p.is_file()}
        expected_files = set(files.keys())
        if actual_files != expected_files:
            print(
                f"CHECK FAIL [{label}]: file set mismatch got={sorted(actual_files)} expected={sorted(expected_files)}",
                file=sys.stderr,
            )
            return False
        for name, expected_raw in sorted(files.items()):
            actual_raw = (out_dir / name).read_bytes()
            if actual_raw != expected_raw:
                print(f"CHECK FAIL [{label}]: byte diff in {out_dir / name}", file=sys.stderr)
                return False
        print(f"CHECK OK [{label}]: bundle_sha256={manifest_sha}")
        return True

    out_dir.mkdir(parents=True, exist_ok=True)
    # Remove any stale files in out_dir not in expected manifest
    for existing in list(out_dir.iterdir()):
        if existing.is_file() and existing.name not in files:
            existing.unlink()
    for name, raw in sorted(files.items()):
        (out_dir / name).write_bytes(raw)
    print(f"BUILT [{label}] -> {out_dir} (bundle_sha256={manifest_sha})")
    return True


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Validate & compile Takhrij V2 question bundles")
    parser.add_argument("--check", action="store_true", help="Verify zero drift without writing")
    parser.add_argument(
        "--skip-dev-fixture",
        action="store_true",
        help="Only build/check the production bundle",
    )
    args = parser.parse_args(argv)

    prod_files = compile_bundle_files(dev_fixture=False)
    prod_sha = sha256_bytes(prod_files["manifest.json"])
    ok = write_or_check(PROD_OUT_DIR, prod_files, args.check, "production")

    if not args.skip_dev_fixture:
        dev_files = compile_bundle_files(dev_fixture=True)
        dev_sha = sha256_bytes(dev_files["manifest.json"])
        if prod_sha == dev_sha:
            print("ERROR: production and dev_fixture bundle_sha256 MUST differ!", file=sys.stderr)
            return 1
        ok = write_or_check(DEV_OUT_DIR, dev_files, args.check, "dev_fixture") and ok

    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
