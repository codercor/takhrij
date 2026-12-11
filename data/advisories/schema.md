# Open Mawdu'at Advisory Database Schema (`MWD-YYYY-NNNN`)

Inspired by [RustSec](https://rustsec.org/) and [OSV](https://osv.dev/), every file in `data/advisories/MWD-*.toml` documents a **verifiably fabricated, baseless, misattributed, viral chain-message, or weak-wording religious claim, dua, or hadith**.

## Scholarly Governance Policy (Mandatory for PRs)

1. **No Sectarian or Fiqh Disputes:** Advisories MUST address **textual provenance, attribution accuracy, or consensus hadith criticism (*takhrij*)** — never legitimate differences among classical Sunni *madhhabs* or theological schools.
2. **Primary Citations Required:** Every advisory MUST include at least one verifiable scholarly citation (e.g., Ibn al-Jawzi *al-Mawdu'at*, al-Suyuti *al-La'ali al-Masnu'ah*, al-Sakhawi *al-Maqasid al-Hasanah*, al-Ajluni *Kashf al-Khafa*, Ali al-Qari *al-Asrar al-Marfu'ah*, al-Albani *Silsilah al-Da'ifah*, TDV İslam Ansiklopedisi, Diyanet DİYK).
3. **Distinguish Attribution from Meaning:** If a widely circulated phrase has a sound meaning (or a legitimate personal dua form) despite lacking an authentic *isnad* to the Prophet (ﷺ), state that clearly and provide an `authentic_alternative`.

## TOML Schema

```toml
id = "MWD-2026-0001"
title = "Short English title"
title_tr = "Kısa Türkçe başlık"
# Verdict classes:
#   fabricated_mawdu        - Consensus fabricated / mawdu' narration or ritual claim
#   baseless_la_asla        - No known chain of transmission (la asla lahu)
#   misattributed           - Known saying of a scholar/proverb falsely attributed to the Prophet
#   viral_chain_hoax        - Social media / WhatsApp chain-forwarding threat or numerical miracle hoax
#   weak_with_authentic_alt - Weak literal wording where an authentic prophetic alternative exists
verdict = "fabricated_mawdu"
category = "dua" # dua | hadith | ritual | chain_hoax | attribution
severity = "high" # high | medium | info

summary_en = "Concise objective explanation in English."
summary_tr = "Türkçe kısa ve objektif açıklama."

# Matching rules (any match triggers diagnostic; keep specific to prevent false positives)
arabic_patterns = ["..."]          # Normalized Arabic phrases
latin_patterns = ["..."]           # Case-insensitive Latin/TR/EN phrases (all words in a pattern or exact substring)
keyword_groups = [["word1", "word2"]] # All tokens in a group must co-occur in the input

citations = [
  "Classical or institutional source reference",
]

authentic_alternative_en = "Optional verified Quranic or Sahih prophetic alternative."
authentic_alternative_tr = "Opsiyonel sahih Kur'an veya sünnet alternatifi."
authentic_ref = "Optional reference (e.g., Quran 2:201 or Sahih al-Bukhari 6306)"
```
