# Data Licenses & Provenance Manifest

`takhrij` strictly separates **source code** (MIT License) from **scriptural texts, classical Arabic hadith matns, translations, and scholarly metadata** so downstream users and commercial redistributors can audit every bundled byte.

## Bundled Datasets & Integrity Hashes

| Dataset | Location | Upstream Source | License / Distribution Terms | SHA-256 |
|---|---|---|---|---|
| **Quran Uthmani Text** (6,236 verses) | `data/quran/quran-uthmani.txt` | [Tanzil Project](https://tanzil.net/) (Version 1.1) | **CC BY 3.0 (Verbatim Only — Modification Prohibited)** | `bf4f57b968d03f4131c070b1e285da9be0e0a108a21c910e872801ca273312c8` |
| **Quran Surah Metadata** (114 surahs) | `data/quran/quran-data.xml` → `data/quran/surah_meta.json` | [Tanzil.info](https://tanzil.net/) Metadata v1.0 (© 2008–2009 Tanzil.info) + original multilingual aliases | **CC BY 3.0** (upstream metadata) + MIT/CC0 alias extensions | Verified in CI |
| **English Quran Translation (Pickthall, 1930)** | `data/quran/en.pickthall.txt` | M. M. Pickthall (d. 1936), formatted file obtained via [Tanzil Translations](https://tanzil.net/trans/) | **See Translation Redistribution Notice below** (historical author >70 yrs p.m.a.; Tanzil translation page specifies personal/non-commercial distribution) | `4aabbfa9d96796f5a6b0217d2c39dce1a3084f772bf6f2650e37082a774e3cc7` |
| **Turkish Quran Translation (Elmalılı Hamdi Yazır)** | `data/quran/tr.yazir.txt` | Elmalılı Muhammed Hamdi Yazır (d. 1942), formatted file obtained via [Tanzil Translations](https://tanzil.net/trans/) | **See Translation Redistribution Notice below** (historical author >70 yrs p.m.a.; Tanzil translation page specifies personal/non-commercial distribution) | `4c9a6bea6a1a093dde296c60fe22b7c5c06cdaedf808fb052c0589bd9910f926` |
| **Packed Quran Asset** (6,236 verses, 1,005.9 KB) | `crates/takhrij-core/assets/quran.tsv.zlib` | Lossless zlib pack of the three Tanzil files above | Preserves upstream Tanzil CC BY 3.0 and translation notices | `1c1203ad0f4aacd20dba2946ee98532afee47681671f2015dc42ad791c272414` |
| **Upstream Sahih al-Bukhari (Arabic)** | `data/hadith/ara-bukhari.min.json` | [`fawazahmed0/hadith-api@1`](https://github.com/fawazahmed0/hadith-api) | **Public Domain classical Arabic + The Unlicense** | `f887d8724f75fb6e1d5d29342a173af5346ad9b933173c85e6e3cb570063ea33` |
| **Upstream Sahih Muslim (Arabic)** | `data/hadith/ara-muslim.min.json` | [`fawazahmed0/hadith-api@1`](https://github.com/fawazahmed0/hadith-api) | **Public Domain classical Arabic + The Unlicense** | `2cb296f3455ff8a3da9f6a0ca3de75da675788b2fb446ad316df297838e48217` |
| **Upstream Forty Hadith of al-Nawawi (Arabic)** | `data/hadith/ara-nawawi.min.json` | [`fawazahmed0/hadith-api@1`](https://github.com/fawazahmed0/hadith-api) | **Public Domain classical Arabic + The Unlicense** | `862c35fbc6af4bc8c1e50e776d37b67a7f6720ee540b30d2747987ec22047b6b` |
| **Packed Lossless Hadith Asset** (14,982 complete records: Bukhari 7,580, Muslim 7,360, Nawawi 40: 42; 2,483.1 KB) | `crates/takhrij-core/assets/sahih_hadith.tsv.zlib` | Lossless, untruncated zlib pack of the three pinned JSON datasets above preserving both `hadithnumber` (sequential) and `arabicnumber` (Arabic edition numbering) | **Public Domain classical Arabic + The Unlicense** (zero modern copyrighted hadith translations bundled) | `7b90be38ec19fe542fe9a57f4663755b1f701b9d99bdb438f0f31d0895704870` |
| **Canonical Ma'thur Duas** (60 entries) | `data/mathur/core_duas.toml` | Quranic verses hydrated directly from verbatim Tanzil text; classical *Kutub al-Sittah* & Imam al-Nawawi's *Al-Adhkar* (d. 676 AH) + original CC0 summaries/transliterations | **Public Domain classical Arabic + CC0 1.0 metadata** | Validated in CI |
| **Hadith Collection Bounds** (12 collections) | `data/citations/hadith_collections.toml` | Factual bibliographic numbering ranges | **CC0 1.0** | Validated in CI |
| **Open Mawdu'at Advisory DB** (75 entries) | `data/advisories/MWD-2026-0001.toml` .. `0075.toml` | Original structured summaries & detection patterns referencing classical public-domain *Mawdu'at* works (Ibn al-Jawzi, al-Suyuti, al-Sakhawi, al-Ajluni, Ali al-Qari) and institutional references (Diyanet DİYK, TDV İA) | **CC BY 4.0 / MIT** | Validated by `takhrij advisory validate` |
| **Canonical V2 Question Graph & Production Bundle** (98 topics, 76 scopes, 192 claims, 152 sources) | `data/questions/` → `crates/takhrij-core/assets/questions/` | Original metadata & lossless migration locked to `catalog.lock.json`; references verbatim Tanzil & `hadith-api@1` editions via UTF-8 byte spans; production bundle ships with `0` approved V2 explanations until human/scholar review completes (`review_pending`) | **MIT (schema/graph/tooling)**; scriptural texts & translations retain upstream terms above | Verified by `scripts/build_question_data.py --check` (`bundle_sha256`: `ce38e42db1425d20508839a35b7a5c95081951a369cf2170ae928e89028d4689`) |

## Verbatim Tanzil Project Copyright Notice & Terms of Use

The following notice is reproduced verbatim from `data/quran/quran-uthmani.txt` in compliance with the Tanzil Project Terms of Use:

```text
#  Tanzil Quran Text (Uthmani, Version 1.1)
#  Copyright (C) 2007-2026 Tanzil Project
#  License: Creative Commons Attribution 3.0
#
#  This copy of the Quran text is carefully produced, highly
#  verified and continuously monitored by a group of specialists
#  at Tanzil Project.
#
#  TERMS OF USE:
#
#  - Permission is granted to copy and distribute verbatim copies
#    of this text, but CHANGING IT IS NOT ALLOWED.
#
#  - This Quran text can be used in any website or application,
#    provided that its source (Tanzil Project) is clearly indicated,
#    and a link is made to tanzil.net to enable users to keep
#    track of changes.
#
#  - This copyright notice shall be included in all verbatim copies
#    of the text, and shall be reproduced appropriately in all files
#    derived from or containing substantial portion of this text.
#
#  Please check updates at: http://tanzil.net/updates/
```

## Translation Redistribution Notice

While the underlying historical translations by Mohammed Marmaduke Pickthall (1930, d. 1936) and Elmalılı Muhammed Hamdi Yazır (1935, d. 1942) predate modern copyright terms in many jurisdictions, the formatted text files `en.pickthall.txt` and `tr.yazir.txt` bundled in `quran.tsv.zlib` were obtained from [Tanzil Translations (`tanzil.net/trans/`)](https://tanzil.net/trans/). Tanzil's translation portal states that its distributed translation files are provided for **personal / non-commercial use** (and modernized Turkish orthography editions may be subject to local editorial rights).

Downstream **commercial redistributors** should independently verify translation rights in their jurisdiction or replace `en.pickthall.txt` and `tr.yazir.txt` with their own licensed or independently digitized public-domain translations before rebuilding `quran.tsv.zlib`.

## Hadith Numbering Provenance

`sahih_hadith.tsv.zlib` preserves two verbatim string identifiers per record exactly as published by `fawazahmed0/hadith-api@1`:

- **`hadith_number`**: Sequential record identifier in the upstream JSON edition (e.g., Muslim sequential `6853`, `6854`).
- **`arabic_number`**: Arabic edition numbering as recorded in upstream JSON (e.g., Muslim `2699.01`, `2699.02`, `715.10`; 148 introduction/Muqaddimah records in Muslim have an empty `arabic_number`).

For `muslim`, `takhrij lookup muslim:<N>` defaults to `arabic_number` and returns all matching sub-variants in deterministic order, while `takhrij lookup muslim:seq:<N>` queries `hadith_number` explicitly without silently switching schemes.

## Explicitly Excluded Third-Party Sources

To avoid license contamination, `takhrij` intentionally **does NOT bundle**:
- **OpenITI Corpus** (CC BY-NC-SA 4.0)
- **Modern copyrighted translations** (e.g., Diyanet *Kur'an Yolu*, Darussalam/Muhsin Khan hadith translations, copyrighted *Hisn al-Muslim* editions)
- **Unverified scraped aggregators** lacking transparent provenance
