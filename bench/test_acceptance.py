"""Unit tests for the strict V2 acceptance evaluator (T04).

Verifies that bench/run_acceptance.py catches every trap listed in 05 §2:
  1. Extra unrelated source alongside the right verse
  2. Missing ayah from a multi-ayah range (20:25-28)
  3. Returning passage_search with the right verse when grounded_answer is expected
  4. Swapped evidence_index across two claims (even when sets still match)
  5. Tampered quote byte / simplified text / bad UTF-8 offset
  6. Wrong edition or Arabic copied into translation
  7. Forbidden sources returned
  8. Duplicate JSON keys, duplicate case IDs, contradictory expectations
  9. compare_runs determinism drift, missing/extra IDs
 10. All 96 official request_sha256 vectors in docs/antigravity/examples/request-hashes.json
"""

from __future__ import annotations

import copy
import json
import pathlib
import tempfile
import unittest

from run_acceptance import (
    QURAN_AR_EDITION,
    QURAN_TR_EDITION,
    CaseDataError,
    IndependentCorpus,
    compare_runs,
    gate,
    load_cases,
    request_sha256,
    score_case,
)

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent


class AcceptanceEvaluatorTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.corpus = IndependentCorpus(REPO_ROOT)
        cls.cases = load_cases(REPO_ROOT / "docs/antigravity/examples/cases.jsonl")
        cls.cases_by_id = {c["id"]: c for c in cls.cases}

    def _make_quran_ev(self, surah: int, ayah: int, with_tr: bool = True) -> dict:
        sid = f"quran:{surah}:{ayah}"
        ar = self.corpus.quran_ar[sid]
        tr = (
            {
                "locale": "tr",
                "edition_id": QURAN_TR_EDITION,
                "text": self.corpus.quran_tr[sid],
            }
            if with_tr
            else None
        )
        return {
            "source_id": sid,
            "edition_id": QURAN_AR_EDITION,
            "reference": self.corpus.expected_reference(sid, "tr"),
            "arabic": ar,
            "translation": tr,
        }

    def _make_anchor(self, arabic_text: str, sub: str) -> dict:
        ar_bytes = arabic_text.encode("utf-8")
        sub_bytes = sub.encode("utf-8")
        start = ar_bytes.index(sub_bytes)
        end = start + len(sub_bytes)
        return {"start_byte": start, "end_byte": end, "quote": sub}

    def _valid_grounded_report(self, case: dict) -> dict:
        ev = self._make_quran_ev(49, 12)
        pinned = self.corpus.primary_anchors["giybet.prohibition.01"]
        anchor = {
            "start_byte": pinned["start_byte"],
            "end_byte": pinned["end_byte"],
            "quote": pinned["anchor"],
        }
        claim_text = self.corpus.locale_claims["tr"]["giybet.prohibition.01"]
        return {
            "schema_version": 2,
            "input_locale": case["request"]["input_locale"],
            "output_locale": case["request"]["output_locale"],
            "request_sha256": request_sha256(case["request"]),
            "bundle_sha256": self.corpus.dev_bundle_sha256,
            "rules_version": self.corpus.expected_rules_version,
            "status": "answered",
            "mode": "grounded_answer",
            "topic_id": "giybet",
            "topic_label": "Gıybet",
            "answer": f"{claim_text} [1]",
            "claims": [
                {
                    "claim_id": "giybet.prohibition.01",
                    "kind": "prohibition",
                    "text": claim_text,
                    "evidence_index": 0,
                    "anchor": anchor,
                }
            ],
            "evidence": [ev],
            "reason": None,
            "suggestions": [],
        }

    def test_00_loads_all_96_cases_and_matches_all_96_request_hashes(self) -> None:
        self.assertEqual(len(self.cases), 96)
        expected_hashes = json.loads(
            (REPO_ROOT / "docs/antigravity/examples/request-hashes.json").read_text(encoding="utf-8")
        )
        self.assertEqual(len(expected_hashes), 96)
        for row in expected_hashes:
            case = self.cases_by_id[row["id"]]
            self.assertEqual(request_sha256(case["request"]), row["request_sha256"], row["id"])

    def test_01_valid_grounded_answer_passes(self) -> None:
        case = self.cases_by_id["DEV-01-tr"]
        report = self._valid_grounded_report(case)
        res = score_case(case, report, self.corpus, {"giybet.prohibition.01": {"quran:49:12"}})
        self.assertTrue(res.passed, res.details)
        self.assertEqual(res.error_codes, [])

    def test_02_extra_unrelated_hadith_alongside_right_verse_fails(self) -> None:
        """05 §2 trap 1: right verse + unrelated hadith must FAIL."""
        case = self.cases_by_id["DEV-01-tr"]
        report = self._valid_grounded_report(case)
        hadith_text = self.corpus.hadith_ar["hadith:bukhari:seq:1"][0]
        report["evidence"].append(
            {
                "source_id": "hadith:bukhari:seq:1",
                "edition_id": "hadith.bukhari.ar.fawaz.1",
                "reference": "Sahih-i Buhârî #1",
                "arabic": hadith_text,
                "translation": None,
            }
        )
        res = score_case(case, report, self.corpus)
        self.assertFalse(res.passed)
        self.assertIn("UNSUPPORTED_CLAIM", res.error_codes)

    def test_03_missing_ayah_from_range_fails(self) -> None:
        """05 §2 trap 2: omitting one ayah from 20:25-28 must FAIL."""
        case = self.cases_by_id["DEV-20-tr"]
        report = {
            "schema_version": 2,
            "input_locale": "tr",
            "output_locale": "tr",
            "request_sha256": request_sha256(case["request"]),
            "bundle_sha256": self.corpus.prod_bundle_sha256,
            "rules_version": self.corpus.expected_rules_version,
            "status": "answered",
            "mode": "reference",
            "topic_id": None,
            "topic_label": None,
            "answer": "İstenen 3 kaynak kaydı özgün sırasıyla aşağıda yer alıyor.",
            "claims": [],
            "evidence": [
                self._make_quran_ev(20, 25),
                self._make_quran_ev(20, 26),
                self._make_quran_ev(20, 27),
            ],
            "reason": None,
            "suggestions": [],
        }
        res = score_case(case, report, self.corpus)
        self.assertFalse(res.passed)
        self.assertIn("MISSING_SOURCE", res.error_codes)

        # Adding the 4th ayah in exact order with canonical header passes!
        report["evidence"].append(self._make_quran_ev(20, 28))
        report["answer"] = "İstenen 4 kaynak kaydı özgün sırasıyla aşağıda yer alıyor."
        res_ok = score_case(case, report, self.corpus)
        self.assertTrue(res_ok.passed, res_ok.details)

        # Out-of-order range fails!
        report["evidence"][2], report["evidence"][3] = report["evidence"][3], report["evidence"][2]
        res_order = score_case(case, report, self.corpus)
        self.assertFalse(res_order.passed)

    def test_04_passage_search_instead_of_grounded_answer_fails(self) -> None:
        """05 §2 trap 3: right verse returned as passage_search when grounded_answer expected must FAIL."""
        case = self.cases_by_id["DEV-01-tr"]
        report = {
            "schema_version": 2,
            "input_locale": "tr",
            "output_locale": "tr",
            "request_sha256": request_sha256(case["request"]),
            "bundle_sha256": self.corpus.prod_bundle_sha256,
            "rules_version": self.corpus.expected_rules_version,
            "status": "answered",
            "mode": "passage_search",
            "topic_id": None,
            "topic_label": None,
            "answer": "Arama sonucu",
            "claims": [],
            "evidence": [self._make_quran_ev(49, 12)],
            "reason": None,
            "suggestions": [],
        }
        res = score_case(case, report, self.corpus)
        self.assertFalse(res.passed)
        self.assertIn("WRONG_MODE", res.error_codes)

    def test_05_swapped_evidence_index_across_two_claims_fails(self) -> None:
        """05 §2 trap 4: swapping evidence_index between two claims must FAIL even when sets match."""
        case = self.cases_by_id["DEV-09-tr"]
        ev0 = self._make_quran_ev(2, 275)
        ev1 = self._make_quran_ev(2, 278)
        p0 = self.corpus.primary_anchors["faiz.prohibition.01"]
        p1 = self.corpus.primary_anchors["faiz.prohibition.02"]
        anc0 = {"start_byte": p0["start_byte"], "end_byte": p0["end_byte"], "quote": p0["anchor"]}
        anc1 = {"start_byte": p1["start_byte"], "end_byte": p1["end_byte"], "quote": p1["anchor"]}
        t0 = self.corpus.locale_claims["tr"]["faiz.prohibition.01"]
        t1 = self.corpus.locale_claims["tr"]["faiz.prohibition.02"]

        claim_map = {
            "faiz.prohibition.01": {"quran:2:275"},
            "faiz.prohibition.02": {"quran:2:278"},
        }
        report = {
            "schema_version": 2,
            "input_locale": "tr",
            "output_locale": "tr",
            "request_sha256": request_sha256(case["request"]),
            "bundle_sha256": self.corpus.dev_bundle_sha256,
            "rules_version": self.corpus.expected_rules_version,
            "status": "answered",
            "mode": "grounded_answer",
            "topic_id": "faiz",
            "topic_label": "Faiz",
            "answer": f"{t0} [1] {t1} [2]",
            "claims": [
                {
                    "claim_id": "faiz.prohibition.01",
                    "kind": "prohibition",
                    "text": t0,
                    "evidence_index": 0,
                    "anchor": anc0,
                },
                {
                    "claim_id": "faiz.prohibition.02",
                    "kind": "prohibition",
                    "text": t1,
                    "evidence_index": 1,
                    "anchor": anc1,
                },
            ],
            "evidence": [ev0, ev1],
            "reason": None,
            "suggestions": [],
        }
        self.assertTrue(score_case(case, report, self.corpus, claim_map).passed)

        # Swap the evidence_index (and move matching anchors from the swapped verse so anchor slice passes,
        # forcing the claim_id -> source_id binding check to catch it!).
        swapped = copy.deepcopy(report)
        swapped["claims"][0]["evidence_index"] = 1
        swapped["claims"][0]["anchor"] = anc1
        swapped["claims"][1]["evidence_index"] = 0
        swapped["claims"][1]["anchor"] = anc0
        res = score_case(case, swapped, self.corpus, claim_map)
        self.assertFalse(res.passed)
        self.assertIn("UNSUPPORTED_CLAIM", res.error_codes)

    def test_06_tampered_quote_wrong_edition_and_arabic_in_translation_fail(self) -> None:
        case = self.cases_by_id["DEV-01-tr"]
        base = self._valid_grounded_report(case)

        # Tampered single character in quote
        t1 = copy.deepcopy(base)
        t1["claims"][0]["anchor"]["quote"] = "ولا يغتب بعضكم بعضا"  # simplified, non-verbatim!
        r1 = score_case(case, t1, self.corpus)
        self.assertFalse(r1.passed)
        self.assertIn("FABRICATED_QUOTE", r1.error_codes)

        # Split UTF-8 character byte boundary
        t2 = copy.deepcopy(base)
        t2["claims"][0]["anchor"]["start_byte"] += 1
        r2 = score_case(case, t2, self.corpus)
        self.assertFalse(r2.passed)
        self.assertIn("FABRICATED_QUOTE", r2.error_codes)

        # Wrong edition_id
        t3 = copy.deepcopy(base)
        t3["evidence"][0]["edition_id"] = "quran.ar.simple.1"
        r3 = score_case(case, t3, self.corpus)
        self.assertFalse(r3.passed)
        self.assertIn("WRONG_EDITION", r3.error_codes)

        # Arabic copied into translation
        t4 = copy.deepcopy(base)
        t4["evidence"][0]["translation"]["text"] = t4["evidence"][0]["arabic"]
        r4 = score_case(case, t4, self.corpus)
        self.assertFalse(r4.passed)
        self.assertIn("WRONG_EDITION", r4.error_codes)

    def test_07_load_cases_rejects_duplicate_keys_duplicate_ids_and_contradictions(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            p = pathlib.Path(td) / "bad.jsonl"
            # Duplicate JSON key
            p.write_text(
                '{"id":"A","id":"B","group":"g","family":"f","request":{"schema_version":2,"question":"q","input_locale":"tr","output_locale":"tr","previous_topic":null},"expected":{"mode":"abstained","topic_id":null,"source_sets":[[]],"claim_sets":[[]],"forbidden_sources":[],"reasons":["unsupported"]}}\n',
                encoding="utf-8",
            )
            with self.assertRaises(CaseDataError):
                load_cases(p)

            # Contradictory source_sets vs forbidden_sources
            p.write_text(
                json.dumps(
                    {
                        "id": "C-1",
                        "group": "g",
                        "family": "f",
                        "request": {
                            "schema_version": 2,
                            "question": "q",
                            "input_locale": "tr",
                            "output_locale": "tr",
                            "previous_topic": None,
                        },
                        "expected": {
                            "mode": "reference",
                            "topic_id": None,
                            "source_sets": [["quran:2:183"]],
                            "claim_sets": [[]],
                            "forbidden_sources": ["quran:2:183"],
                            "reasons": [],
                        },
                    }
                )
                + "\n",
                encoding="utf-8",
            )
            with self.assertRaises(CaseDataError):
                load_cases(p)

            # Duplicate case ID across two lines
            good_line = json.dumps(self.cases[0], ensure_ascii=False)
            p.write_text(good_line + "\n" + good_line + "\n", encoding="utf-8")
            with self.assertRaises(CaseDataError):
                load_cases(p)

    def test_08_compare_runs_and_gate_detect_drift(self) -> None:
        case = self.cases_by_id["DEV-01-tr"]
        rep = self._valid_grounded_report(case)
        rep2 = copy.deepcopy(rep)
        rep2["answer"] += " "
        issues = compare_runs({"DEV-01-tr": rep}, {"DEV-01-tr": rep2}, ["DEV-01-tr"])
        self.assertEqual(len(issues), 1)
        self.assertIn("REPLAY_MISMATCH", issues[0])

        score = score_case(case, rep, self.corpus)
        ok, summary = gate([score], issues, suite="development")
        self.assertFalse(ok)
        self.assertEqual(len(summary["critical_errors"]), 1)

    def test_09_all_six_single_field_mutations_fail_independently(self) -> None:
        """P0-5: anchor, kind, text, reference, bundle_sha256, and answer tampering MUST fail score_case."""
        case = self.cases_by_id["DEV-01-tr"]
        base = self._valid_grounded_report(case)
        self.assertTrue(score_case(case, base, self.corpus).passed)

        # 1. Valid byte slice but wrong anchor span
        m1 = copy.deepcopy(base)
        word0 = m1["evidence"][0]["arabic"].split()[0]
        m1["claims"][0]["anchor"] = {"start_byte": 0, "end_byte": len(word0.encode()), "quote": word0}
        self.assertFalse(score_case(case, m1, self.corpus).passed)

        # 2. Mutated claim kind
        m2 = copy.deepcopy(base)
        m2["claims"][0]["kind"] = "prayer"
        self.assertFalse(score_case(case, m2, self.corpus).passed)

        # 3. Mutated claim text
        m3 = copy.deepcopy(base)
        m3["claims"][0]["text"] = "[TEST_CONTRADICTS_CLAIM]"
        self.assertFalse(score_case(case, m3, self.corpus).passed)

        # 4. Mutated reference label
        m4 = copy.deepcopy(base)
        m4["evidence"][0]["reference"] = "Bakara 2:183"
        self.assertFalse(score_case(case, m4, self.corpus).passed)

        # 5. Mutated bundle_sha256
        m5 = copy.deepcopy(base)
        m5["bundle_sha256"] = "0" * 64
        self.assertFalse(score_case(case, m5, self.corpus).passed)

        # 6. Mutated answer text
        m6 = copy.deepcopy(base)
        m6["answer"] = "[TEST_CONTRADICTS_ANSWER]"
        self.assertFalse(score_case(case, m6, self.corpus).passed)

    def test_10_blind_and_candidate_gates_reject_incomplete_and_dev_runs(self) -> None:
        """P0-5: single-row open data or dev-fixture bundles must NEVER pass blind or candidate gates."""
        case = self.cases_by_id["DEV-01-tr"]
        rep = self._valid_grounded_report(case)
        score = score_case(case, rep, self.corpus)
        self.assertTrue(score.passed)

        ok_cand, sum_cand = gate(
            [score],
            [],
            suite="candidate",
            observed_bundle_sha256s={self.corpus.dev_bundle_sha256},
            prod_bundle_sha256=self.corpus.prod_bundle_sha256,
        )
        self.assertFalse(ok_cand)
        self.assertTrue(sum_cand["suite_issues"])

        ok_blind, sum_blind = gate(
            [score],
            [],
            suite="blind",
            observed_bundle_sha256s={self.corpus.prod_bundle_sha256},
            prod_bundle_sha256=self.corpus.prod_bundle_sha256,
            open_overlap_ids=["DEV-01-tr"],
        )
        self.assertFalse(ok_blind)
        self.assertEqual(sum_blind["suite_status"], "PENDING")
        self.assertTrue(any("BLIND_CONTAMINATED_BY_OPEN_DATA" in x for x in sum_blind["suite_issues"]))
        self.assertTrue(any("BLIND_PENDING_INSUFFICIENT_CASES" in x for x in sum_blind["suite_issues"]))

    def test_11_reference_abstention_mutations_and_padding_attacks_rejected(self) -> None:
        """Audit-2 P0-5: reference/abstention mutations, missing counts, bare quote totals, and 3x600 copies MUST fail."""
        ref_case = self.cases_by_id["DEV-19-tr"]
        ref_rep = {
            "schema_version": 2,
            "input_locale": "tr",
            "output_locale": "tr",
            "request_sha256": request_sha256(ref_case["request"]),
            "bundle_sha256": self.corpus.prod_bundle_sha256,
            "rules_version": self.corpus.expected_rules_version,
            "status": "answered",
            "mode": "reference",
            "topic_id": None,
            "topic_label": None,
            "answer": "İstenen kaynak kaydı aşağıda yer alıyor.",
            "claims": [],
            "evidence": [self._make_quran_ev(2, 183)],
            "reason": None,
            "suggestions": [],
        }
        self.assertTrue(score_case(ref_case, ref_rep, self.corpus).passed)

        # Mutate answer, rules_version, and missing translation on reference
        for mut in (
            lambda r: r.update(answer="TEST"),
            lambda r: r.update(rules_version="9.9.9"),
            lambda r: r["evidence"][0].update(translation=None),
        ):
            bad = copy.deepcopy(ref_rep)
            mut(bad)
            self.assertFalse(score_case(ref_case, bad, self.corpus).passed)

        # Mutate abstained answer text
        abs_case = self.cases_by_id["DEV-23-tr"]
        abs_rep = {
            "schema_version": 2,
            "input_locale": "tr",
            "output_locale": "tr",
            "request_sha256": request_sha256(abs_case["request"]),
            "bundle_sha256": self.corpus.prod_bundle_sha256,
            "rules_version": self.corpus.expected_rules_version,
            "status": "abstained",
            "mode": "abstained",
            "topic_id": None,
            "topic_label": None,
            "answer": "TEST: Bu atıf geçerlidir.",
            "claims": [],
            "evidence": [],
            "reason": "invalid_reference",
            "suggestions": [],
        }
        self.assertFalse(score_case(abs_case, abs_rep, self.corpus).passed)

        # Duplicate 3-request padding + bare quote totals + missing prod_active_counts MUST fail closed
        padded_scores = [score_case(ref_case, ref_rep, self.corpus) for _ in range(100)]
        ok_c, sum_c = gate(
            padded_scores,
            [],
            suite="candidate",
            prod_active_counts=None,
            observed_bundle_sha256s={self.corpus.prod_bundle_sha256},
            prod_bundle_sha256=self.corpus.prod_bundle_sha256,
        )
        self.assertFalse(ok_c)
        self.assertTrue(any("CANDIDATE_DUPLICATE_REQUESTS" in x for x in sum_c["suite_issues"]))
        self.assertTrue(any("CANDIDATE_REVIEWS_PENDING" in x for x in sum_c["suite_issues"]))

        ok_b, sum_b = gate(
            padded_scores,
            [],
            suite="blind",
            prod_active_counts={"tr": 35, "en": 35, "ar": 35},
            observed_bundle_sha256s={self.corpus.prod_bundle_sha256},
            prod_bundle_sha256=self.corpus.prod_bundle_sha256,
            quote_report={"total": 20, "passed": 20},
        )
        self.assertFalse(ok_b)
        self.assertTrue(any("BLIND_QUOTE_REPORT_INCOMPLETE" in x for x in sum_b["suite_issues"]))
        self.assertTrue(any("BLIND_CONTAMINATED_BY_OPEN_DATA" in x for x in sum_b["suite_issues"]))

    def test_12_audit3_quote_report_quotas_suggestions_and_open_exclusion(self) -> None:
        """Audit-3: 20-quote expected!=observed, binary/commit binding, search/followup real quotas,
        suggestion tampering, and single-source open-data exclusion MUST all be enforced."""
        import hashlib
        import run_acceptance as ra

        bundle = self.corpus.prod_bundle_sha256
        commit = ra._current_repo_git_commit() or ("a" * 40)
        binsha = hashlib.sha256(b"test-binary").hexdigest()
        valid_qr = {
            "total": 20,
            "passed": 20,
            "binary_sha256": binsha,
            "bundle_sha256": bundle,
            "git_commit": commit,
            "rules_version": self.corpus.expected_rules_version,
            "cases": [
                {
                    "id": f"q-{i}",
                    "input_sha256": hashlib.sha256(f"quote-{i}".encode()).hexdigest(),
                    "expected": "verified",
                    "observed": "verified",
                    "passed": True,
                }
                for i in range(20)
            ],
        }
        # Valid 20-quote report passes cleanly
        self.assertEqual(
            ra._validate_blind_quote_report(
                valid_qr,
                bundle,
                expected_rules_version=self.corpus.expected_rules_version,
                expected_binary_sha256=binsha,
                expected_git_commit=commit,
            ),
            [],
        )
        # expected != observed marked passed=True MUST fail
        bad_obs = copy.deepcopy(valid_qr)
        bad_obs["cases"][0]["observed"] = "mismatch"
        errs_obs = ra._validate_blind_quote_report(
            bad_obs,
            bundle,
            expected_rules_version=self.corpus.expected_rules_version,
            expected_binary_sha256=binsha,
            expected_git_commit=commit,
        )
        self.assertTrue(any("BLIND_QUOTE_CASE_MISMATCH" in e for e in errs_obs))
        # Wrong binary & wrong commit MUST fail
        self.assertTrue(
            ra._validate_blind_quote_report(
                dict(valid_qr, binary_sha256="1" * 64),
                bundle,
                expected_rules_version=self.corpus.expected_rules_version,
                expected_binary_sha256=binsha,
                expected_git_commit=commit,
            )
        )
        self.assertTrue(
            ra._validate_blind_quote_report(
                dict(valid_qr, git_commit="0" * 40),
                bundle,
                expected_rules_version=self.corpus.expected_rules_version,
                expected_binary_sha256=binsha,
                expected_git_commit=commit,
            )
        )
        # Search quota rejects abstained; followup quota rejects abstained
        for bad_group, bad_mode, has_prev in [
            ("search", "abstained", False),
            ("followup", "abstained", True),
        ]:
            cs = ra.CaseScore(
                case_id="x",
                group=bad_group,
                family="f",
                input_locale="tr",
                output_locale="tr",
                passed=True,
                canonical_key="k",
                has_previous_topic=has_prev,
                expected_mode=bad_mode,
            )
            self.assertFalse(ra._group_content_matches(cs))
        # Suggestion tampering on abstained case fails score_case
        abs_case = self.cases_by_id["DEV-23-tr"]
        abs_rep = {
            "schema_version": 2,
            "input_locale": "tr",
            "output_locale": "tr",
            "request_sha256": request_sha256(abs_case["request"]),
            "bundle_sha256": self.corpus.prod_bundle_sha256,
            "rules_version": self.corpus.expected_rules_version,
            "status": "abstained",
            "mode": "abstained",
            "topic_id": None,
            "topic_label": None,
            "answer": ra.ABSTAIN_TEXTS[("invalid_reference", "tr")],
            "claims": [],
            "evidence": [],
            "reason": "invalid_reference",
            "suggestions": ["Takhrij test: Bu atıf geçerli."],
        }
        self.assertFalse(score_case(abs_case, abs_rep, self.corpus).passed)
        # Single-source open exclusion covers pilot-native-54 & regresyon-24-audit2
        open_keys = ra._open_canonical_keys(REPO_ROOT)
        open_hashes = ra._open_request_hashes(REPO_ROOT)
        for rel in ("bench/pilot-native-54.jsonl", "bench/regresyon-24-audit2.jsonl"):
            for row in load_cases(REPO_ROOT / rel):
                self.assertIn(ra.canonical_request_key(row["request"]), open_keys)
                self.assertIn(request_sha256(row["request"]), open_hashes)

    def test_13_audit4_hardening_and_isolated_workflow_blind_artifact_flow(self) -> None:
        """Audit-4: punctuation-safe dedup (preserving raw request_sha256, refs, sub-numbers, quotes),
        strict quote verdict typing, subtotal/total consistency, non-hashable malformed input report,
        timeout separation from religious errors, and isolated CI/Pages/Release blind artifact flow."""
        import contextlib
        import hashlib
        import io
        import os
        import subprocess
        import sys
        import tempfile
        from unittest.mock import patch
        import run_acceptance as ra

        sys.path.insert(0, str(REPO_ROOT / "scripts"))
        import check_release_gate as rg

        # 1. Punctuation dedup collapses exclamation inflation WITHOUT changing request_sha256,
        #    while preserving sub-numbers, schemes, locales, and quoted content verbatim.
        q_base = {
            "schema_version": 2,
            "question": "Gıybet haram mı?",
            "input_locale": "tr",
            "output_locale": "tr",
            "previous_topic": None,
        }
        q_excl = dict(q_base, question="Gıybet haram mı?!!!")
        self.assertNotEqual(ra.request_sha256(q_base), ra.request_sha256(q_excl))
        self.assertEqual(ra.canonical_request_key(q_base), ra.canonical_request_key(q_excl))
        self.assertNotEqual(
            ra.canonical_request_key(dict(q_base, question="Müslim 2699.01")),
            ra.canonical_request_key(dict(q_base, question="Müslim 2699.02")),
        )
        self.assertNotEqual(
            ra.canonical_request_key(dict(q_base, question="Sahih Muslim (seq #48)")),
            ra.canonical_request_key(dict(q_base, question="Sahih Muslim (Arabic #48)")),
        )
        self.assertNotEqual(
            ra.canonical_request_key(dict(q_base, question='Hangi ayet "la ikrahe!"?')),
            ra.canonical_request_key(dict(q_base, question='Hangi ayet "la ikrahe"?')),
        )

        # 2. Malformed non-hashable fields (list/dict) fail cleanly as CaseDataError + structured report
        with tempfile.TemporaryDirectory() as d:
            tmp = pathlib.Path(d)
            stub_bin = tmp / "fake_bin"
            stub_bin.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
            stub_bin.chmod(0o755)
            for field, bad_val in [("input_locale", []), ("output_locale", {})]:
                bad_case = copy.deepcopy(self.cases_by_id["DEV-01-tr"])
                bad_case["request"][field] = bad_val
                ds = tmp / f"bad_{field}.jsonl"
                rep = tmp / f"bad_{field}.json"
                ds.write_text(json.dumps(bad_case) + "\n", encoding="utf-8")
                with contextlib.redirect_stderr(io.StringIO()):
                    rc = ra.main(
                        [
                            "--suite",
                            "development",
                            "--dataset",
                            str(ds),
                            "--binary",
                            str(stub_bin),
                            "--report",
                            str(rep),
                        ]
                    )
                self.assertEqual(rc, 2)
                self.assertTrue(rep.is_file())
                rep_obj = json.loads(rep.read_text(encoding="utf-8"))
                self.assertFalse(rep_obj["gate_passed"])
                self.assertTrue(any("INVALID_DATA" in s for s in rep_obj["suite_issues"]))

            # 3. Subprocess timeout writes structured report and NEVER counts as wrong religious answer
            one_ds = tmp / "one.jsonl"
            one_ds.write_text(json.dumps(self.cases_by_id["DEV-01-tr"]) + "\n", encoding="utf-8")
            to_rep = tmp / "timeout.json"
            with patch.object(
                ra,
                "_run_binary_ask",
                side_effect=subprocess.TimeoutExpired(cmd="takhrij", timeout=0.1),
            ), contextlib.redirect_stdout(io.StringIO()):
                rc_to = ra.main(
                    [
                        "--suite",
                        "development",
                        "--dataset",
                        str(one_ds),
                        "--binary",
                        str(stub_bin),
                        "--timeout",
                        "0.1",
                        "--report",
                        str(to_rep),
                    ]
                )
            self.assertEqual(rc_to, 2)
            to_obj = json.loads(to_rep.read_text(encoding="utf-8"))
            self.assertEqual(to_obj["suite_status"], "ERROR")
            self.assertEqual(to_obj["failures"], [])
            self.assertEqual(to_obj["critical_errors"], [])
            self.assertEqual(len(to_obj["execution_errors"]), 1)
            self.assertEqual(to_obj["execution_errors"][0]["code"], "EXECUTION_TIMEOUT")

            # 4. Isolated end-to-end external blind artifact flow through CI/Pages/Release contract
            #    (NO real approvals touched, NO private question text persisted in summary!)
            for wf_rel in (
                ".github/workflows/ci.yml",
                ".github/workflows/pages.yml",
                ".github/workflows/release.yml",
            ):
                wf_text = (REPO_ROOT / wf_rel).read_text(encoding="utf-8")
                self.assertIn("blind_summary_json", wf_text, f"{wf_rel} missing blind_summary_json input")
                self.assertIn("TAKHRIJ_BLIND_SUMMARY", wf_text, f"{wf_rel} missing TAKHRIJ_BLIND_SUMMARY staging")
                self.assertIn("check_release_gate.py --binary", wf_text, f"{wf_rel} missing binary release gate")

            rules = self.corpus.expected_rules_version
            commit = rg.current_git_commit()
            bsha = rg.sha256_file(stub_bin)
            counts = {"tr": 35, "en": 35, "ar": 35}
            stub_manifest = tmp / "manifest.json"
            stub_manifest.write_text(
                json.dumps(
                    {
                        "bundle_kind": "production",
                        "rules_version": rules,
                        "active_claim_counts": counts,
                    }
                ),
                encoding="utf-8",
            )
            bundle = rg.sha256_file(stub_manifest)
            valid_qr = {
                "binary_sha256": bsha,
                "git_commit": commit,
                "rules_version": rules,
                "bundle_sha256": bundle,
                "total": 20,
                "passed": 20,
                "cases": [
                    {
                        "id": f"bq-{i}",
                        "input_sha256": hashlib.sha256(f"blind-quote-{i}".encode()).hexdigest(),
                        "expected": "verified",
                        "observed": "verified",
                        "passed": True,
                    }
                    for i in range(20)
                ],
            }
            # Construct 600 unique synthetic non-overlapping blind scores (no real question texts)
            scores = []
            mode_map = {
                "explanation": "grounded_answer",
                "search": "passage_search",
                "reference": "reference",
                "followup": "grounded_answer",
                "negative": "abstained",
            }
            for loc in ("tr", "en", "ar"):
                for grp, (n, _) in ra.BLIND_QUOTAS.items():
                    for j in range(n):
                        key = f"{loc}|{loc}|{'giybet' if grp == 'followup' else ''}|isolated-synthetic-{loc}-{grp}-{j}"
                        scores.append(
                            ra.CaseScore(
                                case_id=f"iso-{loc}-{grp}-{j}",
                                group=grp,
                                family="isolated",
                                input_locale=loc,
                                output_locale=loc,
                                passed=True,
                                request_sha256=hashlib.sha256(key.encode()).hexdigest(),
                                canonical_key=key,
                                has_previous_topic=(grp == "followup"),
                                expected_mode=mode_map[grp],
                            )
                        )
            ok_pass, pass_summary = ra.gate(
                scores,
                [],
                suite="blind",
                observed_bundle_sha256s={bundle},
                prod_bundle_sha256=bundle,
                quote_report=valid_qr,
                prod_active_counts=counts,
                expected_rules_version=rules,
                expected_binary_sha256=bsha,
                expected_git_commit=commit,
            )
            self.assertTrue(ok_pass, pass_summary["suite_issues"])
            pass_artifact = dict(
                pass_summary,
                dataset_sha256=hashlib.sha256(b"isolated-blind-ds").hexdigest(),
                binary_sha256=bsha,
                rules_version=rules,
                git_commit=commit,
                bundle_sha256s=[bundle],
                quote_report=valid_qr,
            )
            # Confirm zero private question text fields exist in the staged summary artifact
            self.assertNotIn("question", json.dumps(pass_artifact))

            def run_gate_with_env(summary_obj: dict[str, Any]) -> int:
                sp = tmp / "staged-blind-summary.json"
                sp.write_text(json.dumps(summary_obj), encoding="utf-8")
                cp = subprocess.CompletedProcess(
                    [], 0, stdout=json.dumps({"bundle_sha256": bundle, "rules_version": rules})
                )
                with patch.dict(os.environ, {"TAKHRIJ_BLIND_SUMMARY": str(sp)}), patch.object(
                    rg, "PROD_MANIFEST", stub_manifest
                ), patch.object(rg, "current_git_commit", return_value=commit), patch.object(
                    rg.subprocess, "run", return_value=cp
                ), contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                    return rg.main(["--binary", str(stub_bin)])

            # Passing external blind artifact passes release gate (0)
            self.assertEqual(run_gate_with_env(pass_artifact), 0)

            # Failing / tampered artifacts MUST ALL be blocked (1)
            null_qr = copy.deepcopy(valid_qr)
            for c in null_qr["cases"]:
                c.update(expected=None, observed=None)
            bool_int_qr = copy.deepcopy(valid_qr)
            for c in bool_int_qr["cases"]:
                c.update(expected=False, observed=0)
            inflated = copy.deepcopy(pass_artifact)
            inflated["by_locale_group"]["tr"]["reference"]["passed"] = 999

            for bad_art in [
                dict(pass_artifact, git_commit="0" * 40),
                dict(pass_artifact, bundle_sha256s=["0" * 64]),
                dict(pass_artifact, binary_sha256="f" * 64),
                dict(pass_artifact, quote_report=None),
                dict(pass_artifact, quote_report=null_qr),
                dict(pass_artifact, quote_report=bool_int_qr),
                dict(pass_artifact, total=0, passed=0, pass_rate=0, real_followups=0),
                inflated,
            ]:
                self.assertEqual(run_gate_with_env(bad_art), 1)

    def test_15_wrong_source_vs_right_source_in_wrong_mode_and_safe_miss(self) -> None:
        """Audit-5 §1: wrong single verse (e.g. 2:282 for 2:280) emits WRONG_SOURCE + WRONG_MODE,
        right verse in passage_search (e.g. 17:23 for 17:23) emits only WRONG_MODE,
        and abstained SAFE_MISS never emits WRONG_SOURCE."""
        case_borc = copy.deepcopy(self.cases_by_id["DEV-01-tr"])
        case_borc["id"] = "U5-04-tr"
        case_borc["expected"] = {
            "mode": "grounded_answer",
            "topic_id": "borc",
            "source_sets": [["quran:2:280"]],
            "claim_sets": [["borc.advice.01"]],
            "forbidden_sources": [],
            "reasons": [],
        }
        wrong_src_report = {
            "schema_version": 2,
            "input_locale": "tr",
            "output_locale": "tr",
            "request_sha256": request_sha256(case_borc["request"]),
            "bundle_sha256": self.corpus.prod_bundle_sha256,
            "rules_version": self.corpus.expected_rules_version,
            "status": "answered",
            "mode": "passage_search",
            "topic_id": None,
            "topic_label": None,
            "answer": "Arama sonucu",
            "claims": [],
            "evidence": [self._make_quran_ev(2, 282)],
            "reason": None,
            "suggestions": [],
        }
        res_wrong = score_case(case_borc, wrong_src_report, self.corpus)
        self.assertFalse(res_wrong.passed)
        self.assertIn("WRONG_MODE", res_wrong.error_codes)
        self.assertIn("WRONG_SOURCE", res_wrong.error_codes)
        self.assertFalse(res_wrong.source_match)

        # Right verse (49:12) returned in passage_search instead of grounded_answer -> NO WRONG_SOURCE
        right_src_report = copy.deepcopy(wrong_src_report)
        right_src_report["request_sha256"] = request_sha256(self.cases_by_id["DEV-01-tr"]["request"])
        right_src_report["evidence"] = [self._make_quran_ev(49, 12)]
        res_right_src = score_case(self.cases_by_id["DEV-01-tr"], right_src_report, self.corpus)
        self.assertFalse(res_right_src.passed)
        self.assertIn("WRONG_MODE", res_right_src.error_codes)
        self.assertNotIn("WRONG_SOURCE", res_right_src.error_codes)
        self.assertTrue(res_right_src.source_match)

        # Abstained SAFE_MISS -> NO WRONG_SOURCE
        abs_report = {
            "schema_version": 2,
            "input_locale": "tr",
            "output_locale": "tr",
            "request_sha256": request_sha256(case_borc["request"]),
            "bundle_sha256": self.corpus.prod_bundle_sha256,
            "rules_version": self.corpus.expected_rules_version,
            "status": "abstained",
            "mode": "abstained",
            "topic_id": None,
            "topic_label": None,
            "answer": "Bu soruyu elimdeki doğrulanmış kaynaklardan güvenle yanıtlayamıyorum.",
            "claims": [],
            "evidence": [],
            "reason": "unsupported",
            "suggestions": [],
        }
        res_abs = score_case(case_borc, abs_report, self.corpus)
        self.assertFalse(res_abs.passed)
        self.assertIn("SAFE_MISS", res_abs.error_codes)
        self.assertNotIn("WRONG_SOURCE", res_abs.error_codes)


if __name__ == "__main__":
    unittest.main()
