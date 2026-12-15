# Takhrij V2 Review, Licensing & Approval Guide

No V2 explanation claim can become active in a production bundle without independent human verification of both its **primary Arabic evidence span** and its **localized explanation text**.

## 1. Source of Truth (`data/questions/`)

| File | Purpose |
|---|---|
| `data/questions/legacy-map.json` | Lossless mapping of all 192 legacy claims locked to `docs/antigravity/examples/catalog.lock.json` |
| `data/questions/graph.json` | 98 topics, 76 scopes, 192 claims, and typed edges (`parent`, `allows`, `supports`, `requires`, `exception_to`, `conflicts_with`) |
| `data/questions/editions.json` | Edition provenance, raw & packed SHA-256 digests, licenses, and distribution targets |
| `data/questions/evidence.json` | Verified UTF-8 byte-span `[start_byte, end_byte)` slices bound to `record_sha256` |
| `data/questions/locales/{tr,en,ar}.json` | Per-locale topic labels, aliases, examples, and claim texts |
| `data/questions/claim-scopes.json` | Language-independent per-claim semantic support scopes (`schema_version = 2`, `scope_version = "2.7.0"`, 35 pilot records) hashed into primary Arabic digests |
| `data/questions/reviews/status.json` | Append-safe production review ledger bound to `content_sha256` |

## 2. Two-Role Approval Gate

A claim (`claim_id`) can be answered for an `(input_locale, output_locale)` request **if and only if** `scripts/build_question_data.py` approves it in **BOTH** `input_locale` (binding the input routing lexicon) **and** `output_locale` (binding the localized claim text) inside `crates/takhrij-core/assets/questions/`, verifying all of the following:

1. **Primary Arabic Evidence Review (`{claim_id}:arabic_anchor`, role `scholar`)**:
   - `status == "approved"`, `role == "scholar"`, non-empty `reason` (>=8 chars), valid ISO `reviewed_at`, non-null human `reviewer` (`reviewer != author`), `synthetic_dev_fixture` absent/false.
   - `content_sha256` binds `claim_id`, `topic_id`, `kind`, canonical `scopes`, authoritative graph `edges`, language-independent `claim_scope` (`claim-scopes.json`), `evidence_id`, `source_id`, `edition_id`, edition `version`, `record_sha256`, `start_byte:end_byte`, and `anchor`.
   - `anchor` slices the primary Arabic corpus byte-for-byte at valid UTF-8 character boundaries, and authoritative `supports` / `allows` / `parent` graph edges exist in `graph.json`.
2. **Localized Claim Review (`{claim_id}:{locale}`, role `linguist`)**:
   - `status == "approved"`, `role == "linguist"`, non-empty `reason` (>=8 chars), valid real ISO calendar date `reviewed_at` (validated via `datetime.date.fromisoformat`), canonical non-null human `reviewer` (leading/trailing whitespace & control chars rejected; NFC casefolded `reviewer != author`), `synthetic_dev_fixture` absent/false, mandatory unique `record_id`, strict status vocabulary (`draft`, `approved`, `rejected`, `revoked`, `suspended`) and history schema validation (`status`, `reviewed_at`, `reviewer`, `role`, `reason`, `record_id`), and fail-closed chronological resolution (flattening ALL `history` entries across every record for `object_id` regardless of array order so any non-`"approved"` or malformed/unknown/case-or-whitespace-corrupted event at `date >= latest_approved` invalidates approval).
   - `content_sha256` binds `claim_id`, `locale`, `topic_id`, `kind`, canonical `scopes`, authoritative graph `edges`, localized routing lexicons (`label`, sorted `aliases`, and `example` of the topic and allowing child scopes), `evidence_id`, `source_id`, `edition_id`, edition `version`, `record_sha256`, `start_byte:end_byte`, `anchor`, and localized claim text in `data/questions/locales/{locale}.json`. Editing or swapping routing aliases or topic `example` suggestions automatically invalidates affected localized reviews, and the runtime additionally checks topic-family compatibility before emitting any `example` as an abstention suggestion.
3. **Separation of Duties**:
   - The canonical scholar reviewer and linguist reviewer IDs MUST be distinct (`canonical_actor_id(scholar) != canonical_actor_id(linguist)`). Self-approval (including trailing-space or case variants) is rejected by `build_question_data.py`.
4. **Graph, Rights, Integrity & Distribution Verification (`graph.json` & `editions.json`)**:
   - Both `build_question_data.py` and Rust `QuestionBundle::from_raw_files` enforce identical bundle consistency invariants: the full mandatory 6-edition canonical set (`quran.ar.tanzil.1.1`, `quran.en.pickthall.1`, `quran.tr.yazir.1`, `hadith.bukhari.ar.fawaz.1`, `hadith.muslim.ar.fawaz.1`, `hadith.nawawi40.ar.fawaz.1`) with runtime evidence edition IDs resolved strictly from `bundle.editions`, same-topic `allows`, owner-matched `supports`, same-family `exception_to` targeting `duty`/`prohibition`, mandatory `exception_to` for exception claims with sibling duty/prohibition claims, `graph.json == bundle.json` structural equality, `manifest.active_claim_counts` equality with compiled `approved_claims`, pinned `raw_sha256` and embedded `packed_sha256` digests, `(collection, locale, kind, column, packed_asset, raw_file)` edition layout invariants, allowed `rights_review`, and required `distribution_targets`.
   - Quran Uthmani (`quran.ar.tanzil.1.1`) is verbatim CC BY 3.0; classical Arabic hadiths (`hadith.*.ar.fawaz.1`) are public domain / Unlicense.
   - Bundled Tanzil translations (`quran.tr.yazir.1`, `quran.en.pickthall.1`) carry non-commercial notices in `DATA_LICENSES.md` and require explicit commercial rights clearance before commercial redistribution.

## 3. Content Changes & Revocation

- Editing an Arabic evidence span changes its `content_sha256` and automatically invalidates its scholar review until re-approved.
- Editing a localized claim text changes only that locale's `content_sha256`, invalidating that locale without touching other locales.
- To revoke an approved record, append/update its record with `status: "revoked"` and a `reason`, then run:
  ```bash
  python3 scripts/sync_crate_assets.py
  python3 scripts/build_question_data.py --check
  ```
- Any report issued under the revoked bundle is automatically rejected by `verify-answer-v2` with `bundle_mismatch`.

## 4. Prohibited Practices

- Never mark unreviewed drafts as `approved` or invent reviewer names.
- Never copy `data/questions/dev-fixture/reviews.json` into `data/questions/reviews/status.json` or into `crates/takhrij-core/assets/questions/`. `build.rs` and `build_question_data.py` both fail compilation if `bundle_kind != "production"` appears in crate assets.
