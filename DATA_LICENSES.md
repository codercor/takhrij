# Data Licenses & Provenance Manifest

`takhrij` strictly separates **source code** (MIT License) from **scriptural texts, classical Arabic matns, translations, and scholarly metadata** so downstream commercial and open-source users can audit every byte of bundled data.

| Dataset | Location | Upstream Source | License / Status | Integrity (SHA-256) |
|---|---|---|---|---|
| **Quran Uthmani Text** (6,236 verses) | `data/quran/quran-uthmani.txt` | [Tanzil Project](https://tanzil.net/) | **CC BY 3.0 (Verbatim Only — No Modification)** | `bf4f57b968d03f4131c070b1e285da9be0e0a108a21c910e872801ca273312c8` |
| **English Translation (Pickthall, 1930)** | `data/quran/en.pickthall.txt` | Mohammed Marmaduke Pickthall (d. 1936), distributed via [Tanzil](https://tanzil.net/trans/) | **Public Domain** (author >90 yrs post-mortem; Tanzil attribution preserved) | `4aabbfa9d96796f5a6b0217d2c39dce1a3084f772bf6f2650e37082a774e3cc7` |
| **Turkish Translation (Elmalılı Hamdi Yazır)** | `data/quran/tr.yazir.txt` | Elmalılı Muhammed Hamdi Yazır (d. 1942), distributed via [Tanzil](https://tanzil.net/trans/) | **Public Domain author (FSEK 70 yrs p.m.a.)**; distributed via Tanzil with attribution preserved | `4c9a6bea6a1a093dde296c60fe22b7c5c06cdaedf808fb052c0589bd9910f926` |
| **Packed Quran Asset** (6,236 AR+EN+TR, 1,005.9 KB) | `crates/takhrij-core/assets/quran.tsv.zlib` | Lossless zlib pack of the three verbatim files above | Preserves upstream Tanzil CC BY 3.0 & Public Domain notices | `1c1203ad0f4aacd20dba2946ee98532afee47681671f2015dc42ad791c272414` |
| **Sahih Hadith Classical Arabic Matns** (14,956 texts: Bukhari 7,554, Muslim 7,360, Nawawi 40: 42; 986.5 KB) | `crates/takhrij-core/assets/sahih_hadith.tsv.zlib` | Pure classical Arabic texts via [`fawazahmed0/hadith-api@1`](https://github.com/fawazahmed0/hadith-api) (`ara-bukhari`, `ara-muslim`, `ara-nawawi`) | **Public Domain classical Arabic + The Unlicense** (zero modern copyrighted English/Turkish translations bundled) | `11c8c9fb0b891f195418726023299c0009f927ebad3604748a6e2a534a3da4a1` |
| **Surah Metadata & Multilingual Aliases** | `data/quran/surah_meta.json` | Derived from Tanzil metadata + standard Arabic/EN/TR surah nomenclature | **CC0 1.0 / MIT** | Generated & checked in CI |
| **Canonical Ma'thur Duas** (60 entries) | `data/mathur/core_duas.toml` | Primary classical public-domain sources (Quranic Rabbana linked by `(surah, ayah)` to verbatim Tanzil; classical *Kutub al-Sittah* & Imam al-Nawawi's *Al-Adhkar*, d. 676 AH) + original CC0 summaries/transliterations | **Public Domain classical Arabic + CC0 1.0 metadata** | Checked in CI |
| **Hadith Collection Bounds** (12 collections) | `data/citations/hadith_collections.toml` | Factual bibliographic numbering ranges of canonical collections | **CC0 1.0** | Checked in CI |
| **Open Mawdu'at Advisory DB** (75 entries) | `data/advisories/MWD-2026-0001.toml` .. `0075.toml` | Original structured summaries & detection patterns referencing classical public-domain *Mawdu'at* works (Ibn al-Jawzi, al-Suyuti, al-Sakhawi, al-Ajluni, Ali al-Qari) and institutional scholarly citations (Diyanet DİYK, TDV İA) | **CC BY 4.0 / MIT** | Validated by `takhrij advisory validate` |

## Required Tanzil Project Notice

In accordance with the Tanzil Project Terms of Use:
- The Quran text (`quran-uthmani.txt` and its lossless compressed index in `crates/takhrij-core/assets/quran.tsv.zlib`) is distributed **verbatim** from the [Tanzil Project](https://tanzil.net/). **Modification of the Quranic text is strictly prohibited.**
- Any redistribution or application built with `takhrij` that displays or includes the Quranic text must preserve attribution to [Tanzil Project (tanzil.net)](https://tanzil.net/).

## Explicitly Excluded Third-Party Sources

To preserve clean licensing and zero copyright ambiguity, `takhrij` intentionally **does NOT bundle**:
- **OpenITI Corpus** (CC BY-NC-SA 4.0 — incompatible with commercial/MIT reuse)
- **Modern copyrighted translations** (e.g., Diyanet *Kur'an Yolu*, Darussalam/Muhsin Khan modern English hadith translations, copyrighted *Hisn al-Muslim* modern editions)
- **Unverified scraped aggregators** lacking upstream translation rights

Users who wish to add private or licensed translations can load them externally at runtime without modifying this repository.
