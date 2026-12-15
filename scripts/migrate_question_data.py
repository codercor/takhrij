#!/usr/bin/env python3
"""Lossless migration of crates/takhrij-core/assets/facts.tr.json into data/questions/.

Default mode (no --write) performs a read-only audit against
docs/antigravity/examples/catalog.lock.json and existing data/questions/ without
mutating the lock file. Pass --write to generate/refresh data/questions/ from
facts.tr.json and the pinned primary corpora.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import sys
import zlib
from typing import Any

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO_ROOT / "bench"))

from run_acceptance import (  # noqa: E402
    HADITH_EDITIONS,
    QURAN_AR_EDITION,
    QURAN_EN_EDITION,
    QURAN_TR_EDITION,
    IndependentCorpus,
    strict_json_loads,
)

LOCK_PATH = REPO_ROOT / "docs/antigravity/examples/catalog.lock.json"
LEGACY_FACTS_PATH = REPO_ROOT / "crates/takhrij-core/assets/facts.tr.json"
OUT_DIR = REPO_ROOT / "data/questions"

# Verbatim Tanzil Uthmani 1.1 Arabic clauses for the 25 Quranic pilot claims.
# Marked as `draft` in production reviews/status.json until scholar-reviewed.
PILOT_QURAN_ARABIC_ANCHORS: dict[str, str] = {
    "giybet.prohibition.01": "وَلَا يَغْتَب بَّعْضُكُم بَعْضًا",
    "iftira.prohibition.01": "وَٱلَّذِينَ يُؤْذُونَ ٱلْمُؤْمِنِينَ وَٱلْمُؤْمِنَٰتِ بِغَيْرِ مَا ٱكْتَسَبُوا۟ فَقَدِ ٱحْتَمَلُوا۟ بُهْتَٰنًا وَإِثْمًا مُّبِينًا",
    "oruc.duty.01": "يَٰٓأَيُّهَا ٱلَّذِينَ ءَامَنُوا۟ كُتِبَ عَلَيْكُمُ ٱلصِّيَامُ كَمَا كُتِبَ عَلَى ٱلَّذِينَ مِن قَبْلِكُمْ",
    "oruc.purpose.01": "كُتِبَ عَلَيْكُمُ ٱلصِّيَامُ كَمَا كُتِبَ عَلَى ٱلَّذِينَ مِن قَبْلِكُمْ لَعَلَّكُمْ تَتَّقُونَ",
    "oruc.duty.02": "فَمَن شَهِدَ مِنكُمُ ٱلشَّهْرَ فَلْيَصُمْهُ",
    "oruc.exception.01": "وَمَن كَانَ مَرِيضًا أَوْ عَلَىٰ سَفَرٍ فَعِدَّةٌ مِّنْ أَيَّامٍ أُخَرَ",
    "namaz.duty.01": "إِنَّ ٱلصَّلَوٰةَ كَانَتْ عَلَى ٱلْمُؤْمِنِينَ كِتَٰبًا مَّوْقُوتًا",
    "namaz.duty.02": "وَأَقِيمُوا۟ ٱلصَّلَوٰةَ",
    "namaz.advice.01": "يَٰٓأَيُّهَا ٱلَّذِينَ ءَامَنُوا۟ ٱسْتَعِينُوا۟ بِٱلصَّبْرِ وَٱلصَّلَوٰةِ",
    "zekat.duty.01": "وَأَقِيمُوا۟ ٱلصَّلَوٰةَ وَءَاتُوا۟ ٱلزَّكَوٰةَ",
    "faiz.prohibition.01": "وَأَحَلَّ ٱللَّهُ ٱلْبَيْعَ وَحَرَّمَ ٱلرِّبَوٰا۟",
    "faiz.prohibition.02": "يَٰٓأَيُّهَا ٱلَّذِينَ ءَامَنُوا۟ ٱتَّقُوا۟ ٱللَّهَ وَذَرُوا۟ مَا بَقِىَ مِنَ ٱلرِّبَوٰٓا۟ إِن كُنتُم مُّؤْمِنِينَ",
    "sadaka.advice.01": "إِن تُبْدُوا۟ ٱلصَّدَقَٰتِ فَنِعِمَّا هِىَ وَإِن تُخْفُوهَا وَتُؤْتُوهَا ٱلْفُقَرَآءَ فَهُوَ خَيْرٌ لَّكُمْ",
    "sadaka.prohibition.01": "لَا تُبْطِلُوا۟ صَدَقَٰتِكُم بِٱلْمَنِّ وَٱلْأَذَىٰ",
    "anne-baba.duty.01": "وَقَضَىٰ رَبُّكَ أَلَّا تَعْبُدُوٓا۟ إِلَّآ إِيَّاهُ وَبِٱلْوَٰلِدَيْنِ إِحْسَٰنًا",
    "anne-baba.prohibition.01": "فَلَا تَقُل لَّهُمَآ أُفٍّ وَلَا تَنْهَرْهُمَا",
    "anne-baba.advice.01": "وَقُل لَّهُمَا قَوْلًا كَرِيمًا",
    "anne-baba.prayer.01": "وَقُل رَّبِّ ٱرْحَمْهُمَا كَمَا رَبَّيَانِى صَغِيرًا",
    "sabir.advice.01": "يَٰٓأَيُّهَا ٱلَّذِينَ ءَامَنُوا۟ ٱسْتَعِينُوا۟ بِٱلصَّبْرِ وَٱلصَّلَوٰةِ",
    "sabir.description.01": "إِنَّ ٱللَّهَ مَعَ ٱلصَّٰبِرِينَ",
    "kardeslik.description.01": "إِنَّمَا ٱلْمُؤْمِنُونَ إِخْوَةٌ",
    "kardeslik.duty.01": "فَأَصْلِحُوا۟ بَيْنَ أَخَوَيْكُمْ",
    "borc.duty.01": "إِذَا تَدَايَنتُم بِدَيْنٍ إِلَىٰٓ أَجَلٍ مُّسَمًّى فَٱكْتُبُوهُ",
    "borc.duty.02": "وَإِن كَانَ ذُو عُسْرَةٍ فَنَظِرَةٌ إِلَىٰ مَيْسَرَةٍ",
    "borc.advice.01": "وَأَن تَصَدَّقُوا۟ خَيْرٌ لَّكُمْ إِن كُنتُمْ تَعْلَمُونَ",
}

# Draft EN & AR localized metadata and pilot claim texts (12 topics, 35 claims).
# All records remain `draft` / `PENDING` in production until independent human
# language and scholarly review completes.
PILOT_EN: dict[str, Any] = {
    "topics": {
        "giybet": {
            "label": "Backbiting",
            "example": "Is backbiting forbidden?",
            "aliases": [
                "backbiting",
                "gossip",
                "gossiping",
                "backbite",
                "speaking behind someone's back",
                "talking behind someone's back",
                "speaking ill behind someone's back",
            ],
        },
        "iftira": {
            "label": "Slander",
            "example": "How does the hadith define slander?",
            "aliases": [
                "slander",
                "slandering",
                "calumny",
                "false accusation",
                "defamation",
                "buhtan",
            ],
        },
        "oruc": {
            "label": "Fasting",
            "example": "Why was fasting prescribed?",
            "aliases": [
                "fasting",
                "fast",
                "ramadan fasting",
                "fasting in ramadan",
                "sawm",
            ],
        },
        "oruc.kaza-orucu": {
            "label": "Making up missed fasts (illness and travel)",
            "example": "What are the exceptions for fasting?",
            "aliases": [
                "fasting exceptions",
                "exceptions for fasting",
                "making up fasts",
                "missed fasts",
                "fasting while ill",
                "fasting while sick",
                "fasting while traveling",
                "fasting during travel",
            ],
        },
        "namaz": {
            "label": "Prayer (Salah)",
            "example": "Is prayer obligatory?",
            "aliases": [
                "prayer",
                "salah",
                "salat",
                "praying",
                "establishing prayer",
                "performing prayer",
            ],
        },
        "namaz.bes-vakit": {
            "label": "Five daily prayers",
            "example": "What does the hadith say about the five daily prayers?",
            "aliases": ["five daily prayers", "five prayers"],
        },
        "namaz.dosdogru": {
            "label": "Establishing prayer properly",
            "example": "Which verse commands establishing prayer?",
            "aliases": ["establishing prayer properly", "establish prayer"],
        },
        "namaz.farziyet": {
            "label": "Obligation of prayer",
            "example": "Which sources state that prayer is obligatory?",
            "aliases": ["obligation of prayer", "prescribed times of prayer"],
        },
        "zekat": {
            "label": "Zakat",
            "example": "Is zakat obligatory?",
            "aliases": [
                "zakat",
                "zakah",
                "paying zakat",
                "giving zakat",
                "obligatory charity",
                "alms tax",
            ],
        },
        "faiz": {
            "label": "Usury (Riba)",
            "example": "Is usury prohibited?",
            "aliases": [
                "usury",
                "riba",
                "taking usury",
                "charging usury",
                "consuming usury",
                "usurious interest",
            ],
        },
        "faiz.vazgecme": {
            "label": "Giving up remaining usury",
            "example": "Which verse commands giving up remaining usury?",
            "aliases": [
                "giving up remaining usury",
                "giving up usury",
                "leaving usury",
                "abandoning usury",
            ],
        },
        "sadaka": {
            "label": "Charity (Sadaqah)",
            "example": "What does the Quran say about charity?",
            "aliases": [
                "charity",
                "sadaqah",
                "sadaqa",
                "giving charity",
                "voluntary charity",
            ],
        },
        "sadaka.gizli-sadaka": {
            "label": "Giving charity discreetly",
            "example": "What does the verse say about giving charity secretly?",
            "aliases": ["secret charity", "giving charity secretly", "discreet charity"],
        },
        "sadaka.basa-kakma": {
            "label": "Reminding others of charity and causing hurt",
            "example": "What does the verse say about reminding someone of your charity?",
            "aliases": [
                "reminding someone of your charity",
                "reminding of charity",
                "reminding others of charity",
                "spoiling charity",
                "invalidating charity",
                "reproach after charity",
            ],
        },
        "sadaka.her-iyilik": {
            "label": "Every good deed is charity",
            "example": "Which hadith says every good deed is charity?",
            "aliases": ["every good deed is charity", "good deed as charity"],
        },
        "anne-baba": {
            "label": "Kindness to parents",
            "example": "How should we treat parents?",
            "aliases": [
                "parents",
                "kindness to parents",
                "honoring parents",
                "treating parents kindly",
                "mother and father",
            ],
        },
        "anne-baba.of-demek": {
            "label": "Saying 'uff' or rebuking parents",
            "example": "Is saying 'uff' to parents forbidden?",
            "aliases": [
                "saying uff to parents",
                "rebuking parents",
                "scolding parents",
                "disrespecting parents",
            ],
        },
        "anne-baba.merhamet-duasi": {
            "label": "Prayer for mercy for parents",
            "example": "What does the verse teaching a prayer for mercy for parents ask for?",
            "aliases": [
                "prayer for mercy for parents",
                "prayer for parents",
                "supplication for parents",
                "mercy for parents",
                "praying for parents",
            ],
        },
        "sabir": {
            "label": "Patience",
            "example": "What does the Quran say about patience?",
            "aliases": ["patience", "perseverance", "sabr", "being patient"],
        },
        "sabir.yardim-isteme": {
            "label": "Seeking help through patience and prayer",
            "example": "How does the verse advise seeking help through patience?",
            "aliases": [
                "seeking help through patience",
                "seeking help through patience and prayer",
                "seeking help with patience",
                "help through patience",
            ],
        },
        "kardeslik": {
            "label": "Brotherhood of believers",
            "example": "Are believers brothers?",
            "aliases": [
                "brotherhood",
                "brotherhood of believers",
                "believers are brothers",
                "fellow believers",
            ],
        },
        "kardeslik.baristirma": {
            "label": "Reconciling fellow believers",
            "example": "What is commanded about reconciling fellow believers?",
            "aliases": [
                "reconciling fellow believers",
                "reconciling believers",
                "making peace between brothers",
                "reconciling brothers",
                "reconciliation between believers",
            ],
        },
        "kardeslik.kardesine-istemek": {
            "label": "Loving for one's brother what one loves for oneself",
            "example": "What does the hadith say about loving for one's brother what one loves for oneself?",
            "aliases": [
                "loving for one's brother what one loves for oneself",
                "loving for one's brother",
                "wanting for your brother what you want for yourself",
            ],
        },
        "borc": {
            "label": "Debt",
            "example": "What does the Quran say about debt?",
            "aliases": ["debt", "loan", "debts", "borrowing", "lending"],
        },
        "borc.borcu-kaydetme": {
            "label": "Recording a debt due at a fixed time",
            "example": "What is the instruction about recording a debt due at a fixed time?",
            "aliases": [
                "recording a debt",
                "recording a debt due at a fixed time",
                "writing down a debt",
                "writing down debt",
                "fixed term debt",
                "debt due at a fixed time",
            ],
        },
        "borc.odeme-kolayligi": {
            "label": "Granting respite to a debtor in hardship",
            "example": "What does the Quran say about a debtor in hardship?",
            "aliases": [
                "debtor in hardship",
                "granting respite to a debtor",
                "forgiving a debt",
                "giving time to a debtor",
            ],
        },
        "niyet": {
            "label": "Deeds and intentions",
            "example": "What does Bukhari say about deeds and intentions?",
            "aliases": [
                "intentions",
                "intention",
                "deeds and intentions",
                "actions and intentions",
                "actions by intentions",
                "deeds by intentions",
                "niyyah",
            ],
        },
    },
    "claims": {
        "giybet.prohibition.01": "Surah Al-Hujurat prohibits believers from backbiting one another.",
        "giybet.definition.01": "In Sahih Muslim, the Prophet defines backbiting as mentioning about your brother what he dislikes; if what you say is true of him, it is backbiting, and if not, it is slander.",
        "iftira.prohibition.01": "Surah Al-Ahzab states that those who harm believing men and women for what they have not earned bear the burden of slander and a clear sin.",
        "iftira.definition.01": "In Sahih Muslim, the Prophet states that mentioning about your brother what he dislikes when it is not true of him is slander.",
        "oruc.duty.01": "Surah Al-Baqarah states that fasting has been prescribed for believers just as it was prescribed for those before them.",
        "oruc.purpose.01": "Surah Al-Baqarah states that fasting was prescribed for believers so that they may attain God-consciousness (taqwa).",
        "oruc.duty.02": "Surah Al-Baqarah commands whoever witnesses the month of Ramadan to fast during it.",
        "oruc.exception.01": "Surah Al-Baqarah states that whoever is ill or on a journey should make up the missed days of fasting on other days.",
        "oruc.duty.03": "In Sahih al-Bukhari, when asked which fast Allah made obligatory, the Prophet answered the month of Ramadan.",
        "namaz.duty.01": "Surah An-Nisa states that prayer has been enjoined upon believers at fixed times.",
        "namaz.duty.02": "Surah Al-Baqarah commands believers to establish prayer.",
        "namaz.advice.01": "Surah Al-Baqarah advises believers to seek help through patience and prayer.",
        "namaz.duty.03": "In Sahih al-Bukhari, when asked which prayers Allah made obligatory, the Prophet answered the five daily prayers.",
        "zekat.duty.01": "Surah Al-Baqarah commands believers to establish prayer and pay zakat.",
        "zekat.duty.02": "In Sahih al-Bukhari, the Prophet instructed Mu'adh to inform the people of Yemen that Allah made zakat obligatory upon their wealth to be returned to their poor.",
        "faiz.prohibition.01": "Surah Al-Baqarah states that Allah has permitted trade and forbidden usury (riba).",
        "faiz.prohibition.02": "Surah Al-Baqarah commands believers to fear Allah and give up what remains of usury.",
        "sadaka.advice.01": "Surah Al-Baqarah states that disclosing charity is good, while concealing it and giving it to the poor is better.",
        "sadaka.prohibition.01": "Surah Al-Baqarah warns believers not to render their charity worthless by reminders of generosity or hurtful speech.",
        "sadaka.description.01": "In Sahih al-Bukhari, the Prophet states that every good deed is charity.",
        "anne-baba.duty.01": "Surah Al-Isra commands believers to treat their parents with kindness.",
        "anne-baba.prohibition.01": "Surah Al-Isra forbids saying even 'uff' to aging parents or rebuking them.",
        "anne-baba.advice.01": "Surah Al-Isra advises speaking to parents with honorable and kind words.",
        "anne-baba.prayer.01": "Surah Al-Isra teaches believers to pray that Allah have mercy on their parents just as they raised them in childhood.",
        "anne-baba.description.01": "In Sahih al-Bukhari, when asked who is most deserving of good companionship, the Prophet answered 'your mother' three times, then 'your father'.",
        "sabir.advice.01": "Surah Al-Baqarah advises believers to seek help through patience and prayer.",
        "sabir.description.01": "Surah Al-Baqarah states that Allah is with those who are patient.",
        "sabir.description.02": "In Sahih Muslim, the Prophet describes patience as illumination.",
        "kardeslik.description.01": "Surah Al-Hujurat states that believers are brothers.",
        "kardeslik.duty.01": "Surah Al-Hujurat commands believers to make peace and reconcile between their brothers.",
        "kardeslik.description.02": "In Sahih al-Bukhari, the Prophet states that none of you truly believes until he loves for his brother what he loves for himself.",
        "borc.duty.01": "Surah Al-Baqarah commands believers to write down a debt contracted for a fixed term.",
        "borc.duty.02": "Surah Al-Baqarah instructs granting respite to a debtor in hardship until ease arrives.",
        "borc.advice.01": "Surah Al-Baqarah states that remitting a debt as charity for a debtor in hardship is better.",
        "niyet.description.01": "In Sahih al-Bukhari, the Prophet states that deeds are judged by intentions and every person receives what they intended.",
    },
}

PILOT_AR: dict[str, Any] = {
    "topics": {
        "giybet": {
            "label": "الغيبة",
            "example": "هل الغيبة حرام؟",
            "aliases": [
                "الغيبة",
                "غيبة",
                "اغتياب",
                "الاغتياب",
                "ذكر الأخ بما يكره",
                "الكلام في غياب الناس",
            ],
        },
        "iftira": {
            "label": "البهتان والافتراء",
            "example": "ما تعريف البهتان في الحديث؟",
            "aliases": [
                "البهتان",
                "بهتان",
                "الافتراء",
                "افتراء",
                "القذف والبهتان",
            ],
        },
        "oruc": {
            "label": "الصيام",
            "example": "لماذا فُرض الصيام؟",
            "aliases": [
                "الصيام",
                "صيام",
                "الصوم",
                "صوم",
                "صيام رمضان",
                "صوم رمضان",
            ],
        },
        "oruc.kaza-orucu": {
            "label": "قضاء الصيام والمرض والسفر",
            "example": "ما استثناءات الصيام؟",
            "aliases": [
                "قضاء الصيام",
                "استثناءات الصيام",
                "الصيام في السفر",
                "الصيام في المرض",
                "إفطار المريض والمسافر",
            ],
        },
        "namaz": {
            "label": "الصلاة",
            "example": "هل الصلاة فرض؟",
            "aliases": [
                "الصلاة",
                "صلاة",
                "إقامة الصلاة",
                "أداء الصلاة",
                "بالصلاة",
            ],
        },
        "namaz.bes-vakit": {
            "label": "الصلوات الخمس",
            "example": "ما الحديث الوارد في الصلوات الخمس؟",
            "aliases": ["الصلوات الخمس", "خمس صلوات"],
        },
        "namaz.dosdogru": {
            "label": "إقامة الصلاة",
            "example": "ما الآية التي تأمر بإقامة الصلاة؟",
            "aliases": ["إقامة الصلاة"],
        },
        "namaz.farziyet": {
            "label": "فرضية الصلاة",
            "example": "ما الدليل على فرضية الصلاة؟",
            "aliases": ["فرضية الصلاة", "مواقيت الصلاة المفروضة"],
        },
        "zekat": {
            "label": "الزكاة",
            "example": "هل الزكاة فرض؟",
            "aliases": [
                "الزكاة",
                "زكاة",
                "إيتاء الزكاة",
                "أداء الزكاة",
                "والزكاة",
            ],
        },
        "faiz": {
            "label": "الربا",
            "example": "هل الربا حرام؟",
            "aliases": [
                "الربا",
                "ربا",
                "أكل الربا",
                "التعامل بالربا",
            ],
        },
        "faiz.vazgecme": {
            "label": "ترك ما بقي من الربا",
            "example": "ما الآية التي تأمر بترك ما بقي من الربا؟",
            "aliases": ["ترك الربا", "ترك ما بقي من الربا"],
        },
        "sadaka": {
            "label": "الصدقة",
            "example": "ماذا يقول القرآن عن الصدقة؟",
            "aliases": [
                "الصدقة",
                "صدقة",
                "الصدقات",
                "إعطاء الصدقة",
                "التصدق",
            ],
        },
        "sadaka.gizli-sadaka": {
            "label": "إخفاء الصدقة",
            "example": "ما فضل إخفاء الصدقة؟",
            "aliases": ["إخفاء الصدقة", "صدقة السر"],
        },
        "sadaka.basa-kakma": {
            "label": "المنّ والأذى في الصدقة",
            "example": "ماذا تقول الآية عن المنّ بالصدقة؟",
            "aliases": [
                "المن بالصدقة",
                "المنّ بالصدقة",
                "المن والأذى بالصدقة",
                "إبطال الصدقة بالمن",
            ],
        },
        "sadaka.her-iyilik": {
            "label": "كل معروف صدقة",
            "example": "ما الحديث الذي يقول كل معروف صدقة؟",
            "aliases": ["كل معروف صدقة"],
        },
        "anne-baba": {
            "label": "بر الوالدين",
            "example": "كيف نعامل الوالدين؟",
            "aliases": [
                "الوالدين",
                "الوالدان",
                "بر الوالدين",
                "الإحسان إلى الوالدين",
                "معاملة الوالدين",
            ],
        },
        "anne-baba.of-demek": {
            "label": "النهي عن التأفف ونهر الوالدين",
            "example": "هل قول أف للوالدين حرام؟",
            "aliases": [
                "قول أف للوالدين",
                "نهر الوالدين",
                "عقوق الوالدين",
            ],
        },
        "anne-baba.merhamet-duasi": {
            "label": "دعاء الرحمة للوالدين",
            "example": "ما المطلوب في دعاء الرحمة للوالدين في الآية؟",
            "aliases": [
                "دعاء الرحمة للوالدين",
                "الدعاء للوالدين",
                "دعاء للوالدين",
                "الرحمة للوالدين",
            ],
        },
        "sabir": {
            "label": "الصبر",
            "example": "ماذا يقول القرآن عن الصبر؟",
            "aliases": ["الصبر", "صبر", "التصبر"],
        },
        "sabir.yardim-isteme": {
            "label": "الاستعانة بالصبر والصلاة",
            "example": "كيف توصي الآية بالاستعانة بالصبر؟",
            "aliases": [
                "الاستعانة بالصبر",
                "بالاستعانة بالصبر",
                "الاستعانة بالصبر والصلاة",
                "طلب العون بالصبر",
            ],
        },
        "kardeslik": {
            "label": "أخوة المؤمنين",
            "example": "هل المؤمنون إخوة؟",
            "aliases": [
                "الأخوة",
                "أخوة المؤمنين",
                "المؤمنون إخوة",
            ],
        },
        "kardeslik.baristirma": {
            "label": "الإصلاح بين المؤمنين",
            "example": "ما الأمر الوارد في الإصلاح بين المؤمنين؟",
            "aliases": [
                "الإصلاح بين المؤمنين",
                "الإصلاح بين الأخوين",
                "الإصلاح بين الإخوة",
                "الصلح بين المؤمنين",
            ],
        },
        "kardeslik.kardesine-istemek": {
            "label": "محبة الخير للأخ",
            "example": "ما الحديث الوارد في أن يحب المرء لأخيه ما يحب لنفسه؟",
            "aliases": ["أن يحب لأخيه ما يحب لنفسه", "محبة الخير للأخ"],
        },
        "borc": {
            "label": "الدَّين",
            "example": "ماذا يقول القرآن عن الدَّين؟",
            "aliases": ["الدين", "الدَّين", "الديون", "القرض", "الاستدانة"],
        },
        "borc.borcu-kaydetme": {
            "label": "كتابة الدَّين إلى أجل مسمى",
            "example": "ما الأمر بخصوص كتابة الدَّين إلى أجل مسمّى؟",
            "aliases": [
                "كتابة الدين",
                "كتابة الدَّين",
                "كتابة الدين إلى أجل مسمى",
                "كتابة الدَّين إلى أجل مسمّى",
                "توثيق الدين",
            ],
        },
        "borc.odeme-kolayligi": {
            "label": "إنظار المعسر في الدَّين",
            "example": "ما الحكم في إنظار المعسر؟",
            "aliases": ["إنظار المعسر", "التصدق بالدين على المعسر", "تيسير الدين"],
        },
        "niyet": {
            "label": "الأعمال والنيات",
            "example": "ماذا ورد في البخاري عن الأعمال والنيات؟",
            "aliases": [
                "النية",
                "النيات",
                "الأعمال والنيات",
                "الأعمال بالنيات",
                "إنما الأعمال بالنيات",
            ],
        },
    },
    "claims": {
        "giybet.prohibition.01": "تنهى سورة الحجرات المؤمنين عن أن يغتاب بعضهم بعضًا.",
        "giybet.definition.01": "في صحيح مسلم يعرّف النبي ﷺ الغيبة بأنها ذكرك أخاك بما يكره؛ فإن كان فيه ما تقول فقد اغتبته، وإن لم يكن فيه فقد بهتّه.",
        "iftira.prohibition.01": "تبيّن سورة الأحزاب أن الذين يؤذون المؤمنين والمؤمنات بغير ما اكتسبوا قد احتملوا بهتانًا وإثمًا مبينًا.",
        "iftira.definition.01": "في صحيح مسلم يبيّن النبي ﷺ أن ذكر الأخ بما يكره إن لم يكن فيه فهو البهتان.",
        "oruc.duty.01": "تبيّن سورة البقرة أن الصيام كُتب على المؤمنين كما كُتب على الذين من قبلهم.",
        "oruc.purpose.01": "تذكر سورة البقرة أن الصيام فُرض على المؤمنين لعلّهم يتقون.",
        "oruc.duty.02": "تأمر سورة البقرة من شهد شهر رمضان أن يصومه.",
        "oruc.exception.01": "تبيّن سورة البقرة أن من كان مريضًا أو على سفر فعليه قضاء عدّة ما أفطر من أيام أُخر.",
        "oruc.duty.03": "في صحيح البخاري أجاب النبي ﷺ السائل عمّا فرض الله من الصيام بأنه شهر رمضان.",
        "namaz.duty.01": "تبيّن سورة النساء أن الصلاة كانت على المؤمنين كتابًا موقوتًا.",
        "namaz.duty.02": "تأمر سورة البقرة المؤمنين بإقامة الصلاة.",
        "namaz.advice.01": "توصي سورة البقرة المؤمنين بالاستعانة بالصبر والصلاة.",
        "namaz.duty.03": "في صحيح البخاري أجاب النبي ﷺ السائل عمّا فرض الله من الصلاة بأنها الصلوات الخمس.",
        "zekat.duty.01": "تأمر سورة البقرة بإقامة الصلاة وإيتاء الزكاة.",
        "zekat.duty.02": "في صحيح البخاري أمر النبي ﷺ معاذًا أن يُعلم أهل اليمن أن الله فرض عليهم صدقة تُؤخذ من أغنيائهم وتُردّ على فقرائهم.",
        "faiz.prohibition.01": "تبيّن سورة البقرة أن الله أحلّ البيع وحرّم الربا.",
        "faiz.prohibition.02": "تأمر سورة البقرة المؤمنين بتقوى الله وترك ما بقي من الربا.",
        "sadaka.advice.01": "تذكر سورة البقرة أن إبداء الصدقات حسن، وأن إخفاءها وإيتاءها الفقراء خيرٌ لصاحبها.",
        "sadaka.prohibition.01": "تنهى سورة البقرة المؤمنين عن إبطال صدقاتهم بالمنّ والأذى.",
        "sadaka.description.01": "في صحيح البخاري يبيّن النبي ﷺ أن كلّ معروف صدقة.",
        "anne-baba.duty.01": "تأمر سورة الإسراء بالإحسان إلى الوالدين.",
        "anne-baba.prohibition.01": "تنهى سورة الإسراء عن قول أفّ للوالدين عند الكبر وعن نهرهما.",
        "anne-baba.advice.01": "توصي سورة الإسراء بمخاطبة الوالدين قولًا كريمًا.",
        "anne-baba.prayer.01": "تعلّم سورة الإسراء المؤمن أن يدعو لوالديه بالرحمة كما ربّياه صغيرًا.",
        "anne-baba.description.01": "في صحيح البخاري أجاب النبي ﷺ عمّن أحق بحسن الصحابة بقوله «أمك» ثلاثًا ثم «أبوك».",
        "sabir.advice.01": "توصي سورة البقرة المؤمنين بالاستعانة بالصبر والصلاة.",
        "sabir.description.01": "تبيّن سورة البقرة أن الله مع الصابرين.",
        "sabir.description.02": "في صحيح مسلم يصف النبي ﷺ الصبر بأنه ضياء.",
        "kardeslik.description.01": "تبيّن سورة الحجرات أن المؤمنين إخوة.",
        "kardeslik.duty.01": "تأمر سورة الحجرات المؤمنين بالإصلاح بين أخويهم.",
        "kardeslik.description.02": "في صحيح البخاري يبيّن النبي ﷺ أنه لا يؤمن أحدكم حتى يحبّ لأخيه ما يحبّ لنفسه.",
        "borc.duty.01": "تأمر سورة البقرة بكتابة الدَّين إذا تداين المؤمنون إلى أجل مسمّى.",
        "borc.duty.02": "تأمر سورة البقرة بإنظار ذي العسرة إلى ميسرة.",
        "borc.advice.01": "تبيّن سورة البقرة أن التصدّق بالدَّين على المعسر خيرٌ لصاحبه.",
        "niyet.description.01": "في صحيح البخاري يبيّن النبي ﷺ أن الأعمال بالنيات وأن لكل امرئ ما نوى.",
    },
}


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_str(s: str) -> str:
    return sha256_bytes(s.encode("utf-8"))


def canonical_json(obj: Any) -> str:
    return json.dumps(obj, ensure_ascii=False, sort_keys=True, separators=(",", ":")) + "\n"


def pretty_json(obj: Any) -> str:
    return json.dumps(obj, ensure_ascii=False, sort_keys=True, indent=2) + "\n"


def format_source_id(src: dict[str, Any]) -> str:
    if "quran" in src:
        s, a = src["quran"]
        return f"quran:{s}:{a}"
    coll, num = src["hadith"]
    scheme = "arabic" if coll == "muslim" else "seq"
    return f"hadith:{coll}:{scheme}:{num}"


def find_unique_byte_span(haystack: str, needle: str, context: str) -> tuple[int, int]:
    cnt = haystack.count(needle)
    if cnt != 1:
        raise ValueError(f"anchor count={cnt} (expected 1) for {context}: {needle[:60]!r}")
    h_bytes = haystack.encode("utf-8")
    n_bytes = needle.encode("utf-8")
    start = h_bytes.index(n_bytes)
    end = start + len(n_bytes)
    if h_bytes[start:end].decode("utf-8") != needle:
        raise ValueError(f"byte slice mismatch for {context}")
    return start, end


def build_migration() -> dict[str, Any]:
    lock = strict_json_loads(LOCK_PATH.read_text(encoding="utf-8"))
    facts_bytes = LEGACY_FACTS_PATH.read_bytes()
    facts_sha = sha256_bytes(facts_bytes)
    if facts_sha != lock["file_sha256"]:
        raise ValueError(
            f"facts.tr.json sha256 mismatch: got {facts_sha}, lock has {lock['file_sha256']}"
        )
    legacy_topics = strict_json_loads(facts_bytes.decode("utf-8"))
    corpus = IndependentCorpus(REPO_ROOT)

    legacy_map: list[dict[str, Any]] = []
    graph_topics: list[dict[str, Any]] = []
    graph_scopes: list[dict[str, Any]] = []
    graph_claims: list[dict[str, Any]] = []
    graph_edges: list[dict[str, Any]] = []
    evidence_records: list[dict[str, Any]] = []

    tr_topics: dict[str, Any] = {}
    tr_claims: dict[str, str] = {}

    alias_total = 0
    distinct_sources: set[str] = set()
    edge_order = 0

    for t_order, t in enumerate(legacy_topics):
        tid = t["id"]
        alias_total += len(t["aliases"])
        graph_topics.append({"topic_id": tid, "order": t_order})
        tr_topics[tid] = {
            "label": t["label"],
            "example": t["example"],
            "aliases": list(t["aliases"]),
        }

        kind_counters: dict[str, int] = {}
        topic_claims_meta: list[dict[str, Any]] = []
        for idx, fact in enumerate(t["facts"]):
            kind = fact["kind"]
            kind_counters[kind] = kind_counters.get(kind, 0) + 1
            cid = f"{tid}.{kind}.{kind_counters[kind]:02d}"
            sid = format_source_id(fact["source"])
            distinct_sources.add(sid)

            fact_canonical = json.dumps(fact, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
            legacy_map.append(
                {
                    "claim_id": cid,
                    "kind": kind,
                    "legacy_anchor_sha256": sha256_str(fact["anchor"]),
                    "legacy_fact_sha256": sha256_str(fact_canonical),
                    "legacy_index": idx,
                    "legacy_text_sha256": sha256_str(fact["text"]),
                    "source_id": sid,
                    "topic_id": tid,
                }
            )
            graph_claims.append(
                {
                    "claim_id": cid,
                    "kind": kind,
                    "order": idx,
                    "source_id": sid,
                    "topic_id": tid,
                }
            )
            graph_edges.append(
                {
                    "from": tid,
                    "order": edge_order,
                    "relation": "allows",
                    "to": cid,
                }
            )
            edge_order += 1

            tr_claims[cid] = fact["text"]
            topic_claims_meta.append({"claim_id": cid, "kind": kind, "source": fact["source"], "source_id": sid})

            # Legacy evidence record (TR Yazir for Quran, Arabic for Hadith)
            if "quran" in fact["source"]:
                tr_full = corpus.quran_tr[sid]
                sb, eb = find_unique_byte_span(tr_full, fact["anchor"], f"{cid} (tr.yazir)")
                ev_tr_id = f"ev.{cid}.tr.01"
                evidence_records.append(
                    {
                        "anchor": fact["anchor"],
                        "claim_id": cid,
                        "edition_id": QURAN_TR_EDITION,
                        "end_byte": eb,
                        "evidence_id": ev_tr_id,
                        "locale": "tr",
                        "record_sha256": sha256_str(tr_full),
                        "role": "legacy_translation",
                        "source_id": sid,
                        "start_byte": sb,
                    }
                )
                # Pilot Quranic Arabic primary evidence candidate (draft until scholar review)
                if cid in PILOT_QURAN_ARABIC_ANCHORS:
                    ar_full = corpus.quran_ar[sid]
                    ar_anc = PILOT_QURAN_ARABIC_ANCHORS[cid]
                    asb, aeb = find_unique_byte_span(ar_full, ar_anc, f"{cid} (ar.tanzil)")
                    ev_ar_id = f"ev.{cid}.ar.01"
                    evidence_records.append(
                        {
                            "anchor": ar_anc,
                            "claim_id": cid,
                            "edition_id": QURAN_AR_EDITION,
                            "end_byte": aeb,
                            "evidence_id": ev_ar_id,
                            "locale": "ar",
                            "record_sha256": sha256_str(ar_full),
                            "role": "primary_arabic",
                            "source_id": sid,
                            "start_byte": asb,
                        }
                    )
                    graph_edges.append(
                        {
                            "from": ev_ar_id,
                            "order": edge_order,
                            "relation": "supports",
                            "to": cid,
                        }
                    )
                    edge_order += 1
            else:
                coll = fact["source"]["hadith"][0]
                ar_full = corpus.hadith_ar[sid][0]
                asb, aeb = find_unique_byte_span(ar_full, fact["anchor"], f"{cid} (hadith.ar)")
                ev_ar_id = f"ev.{cid}.ar.01"
                evidence_records.append(
                    {
                        "anchor": fact["anchor"],
                        "claim_id": cid,
                        "edition_id": HADITH_EDITIONS[coll],
                        "end_byte": aeb,
                        "evidence_id": ev_ar_id,
                        "locale": "ar",
                        "record_sha256": sha256_str(ar_full),
                        "role": "primary_arabic",
                        "source_id": sid,
                        "start_byte": asb,
                    }
                )
                graph_edges.append(
                    {
                        "from": ev_ar_id,
                        "order": edge_order,
                        "relation": "supports",
                        "to": cid,
                    }
                )
                edge_order += 1

        # Scopes (sub-topics)
        for s_order, sc in enumerate(t.get("scopes", [])):
            full_sid = f"{tid}.{sc['id']}"
            alias_total += len(sc["aliases"])
            allowed_sources = {format_source_id(src) for src in sc["sources"]}
            allowed_kinds = set(sc.get("kinds") or [])
            matched_cids = [
                cm["claim_id"]
                for cm in topic_claims_meta
                if cm["source_id"] in allowed_sources
                and (not allowed_kinds or cm["kind"] in allowed_kinds)
            ]
            if not matched_cids:
                raise ValueError(f"scope {full_sid} matched zero parent claims")

            graph_scopes.append(
                {
                    "claim_ids": matched_cids,
                    "kinds": sorted(allowed_kinds),
                    "order": s_order,
                    "parent": tid,
                    "sources": sorted(allowed_sources),
                    "topic_id": full_sid,
                }
            )
            graph_edges.append(
                {
                    "from": full_sid,
                    "order": edge_order,
                    "relation": "parent",
                    "to": tid,
                }
            )
            edge_order += 1
            for cid in matched_cids:
                graph_edges.append(
                    {
                        "from": full_sid,
                        "order": edge_order,
                        "relation": "allows",
                        "to": cid,
                    }
                )
                edge_order += 1

            tr_topics[full_sid] = {
                "label": sc["label"],
                "example": sc.get("example") or t["example"],
                "aliases": list(sc["aliases"]),
            }

    # Explicit semantic graph relationships (02 §4): link every exception claim to sibling duty/prohibition claims
    claims_by_topic_tmp: dict[str, list[dict[str, Any]]] = {}
    for c in graph_claims:
        claims_by_topic_tmp.setdefault(c["topic_id"], []).append(c)
    for c in graph_claims:
        if c["kind"] == "exception":
            for sib in claims_by_topic_tmp.get(c["topic_id"], []):
                if sib["kind"] in ("duty", "prohibition") and (
                    c["topic_id"] != "oruc" or sib["claim_id"] in ("oruc.duty.01", "oruc.duty.02")
                ):
                    graph_edges.append(
                        {
                            "from": c["claim_id"],
                            "order": edge_order,
                            "relation": "exception_to",
                            "to": sib["claim_id"],
                        }
                    )
                    edge_order += 1

    # Verify exact parity against catalog.lock.json
    stats = {
        "aliases": alias_total,
        "claims": len(graph_claims),
        "distinct_sources": len(distinct_sources),
        "scopes": len(graph_scopes),
        "topics": len(graph_topics),
    }
    if stats != lock["statistics"]:
        raise ValueError(f"statistics mismatch: got {stats}, lock has {lock['statistics']}")

    if legacy_map != lock["claims"]:
        for i, (got, exp) in enumerate(zip(legacy_map, lock["claims"])):
            if got != exp:
                raise ValueError(f"claim lock mismatch at index {i}: got {got}, expected {exp}")
        raise ValueError("claim list length mismatch vs lock")

    got_scopes_lock = [
        {"topic_id": s["topic_id"], "parent": s["parent"], "claim_ids": s["claim_ids"]}
        for s in graph_scopes
    ]
    if got_scopes_lock != lock["scopes"]:
        for i, (got, exp) in enumerate(zip(got_scopes_lock, lock["scopes"])):
            if got != exp:
                raise ValueError(f"scope lock mismatch at index {i}: got {got}, expected {exp}")
        raise ValueError("scope list length mismatch vs lock")

    # Editions catalog (02 §3)
    quran_packed_sha = sha256_bytes((REPO_ROOT / "crates/takhrij-core/assets/quran.tsv.zlib").read_bytes())
    hadith_packed_sha = sha256_bytes(
        (REPO_ROOT / "crates/takhrij-core/assets/sahih_hadith.tsv.zlib").read_bytes()
    )
    editions = {
        "schema_version": 2,
        "editions": [
            {
                "collection": "quran",
                "column": 2,
                "distribution_targets": ["cli", "mcp", "wasm", "offline-html", "extension"],
                "edition_id": QURAN_AR_EDITION,
                "kind": "primary_arabic",
                "license": "CC BY 3.0 (Verbatim Only - Tanzil Project)",
                "locale": "ar",
                "numbering": "surah:ayah",
                "packed_asset": "crates/takhrij-core/assets/quran.tsv.zlib",
                "packed_sha256": quran_packed_sha,
                "provider": "Tanzil Project",
                "raw_file": "data/quran/quran-uthmani.txt",
                "raw_sha256": sha256_bytes((REPO_ROOT / "data/quran/quran-uthmani.txt").read_bytes()),
                "rights_review": "APPROVED_VERBATIM_CC_BY_3_0",
                "version": "1.1",
            },
            {
                "collection": "quran",
                "column": 4,
                "distribution_targets": ["cli", "mcp", "wasm", "offline-html"],
                "edition_id": QURAN_TR_EDITION,
                "kind": "translation",
                "license": "Historical author (d. 1942); Tanzil translation file terms (personal/non-commercial notice in DATA_LICENSES.md)",
                "locale": "tr",
                "numbering": "surah:ayah",
                "packed_asset": "crates/takhrij-core/assets/quran.tsv.zlib",
                "packed_sha256": quran_packed_sha,
                "provider": "Tanzil Translations (Elmalılı Hamdi Yazır)",
                "raw_file": "data/quran/tr.yazir.txt",
                "raw_sha256": sha256_bytes((REPO_ROOT / "data/quran/tr.yazir.txt").read_bytes()),
                "rights_review": "PENDING_COMMERCIAL_CLEARANCE",
                "version": "1",
            },
            {
                "collection": "quran",
                "column": 3,
                "distribution_targets": ["cli", "mcp", "wasm", "offline-html"],
                "edition_id": QURAN_EN_EDITION,
                "kind": "translation",
                "license": "Historical author (d. 1936); Tanzil translation file terms (personal/non-commercial notice in DATA_LICENSES.md)",
                "locale": "en",
                "numbering": "surah:ayah",
                "packed_asset": "crates/takhrij-core/assets/quran.tsv.zlib",
                "packed_sha256": quran_packed_sha,
                "provider": "Tanzil Translations (M. M. Pickthall)",
                "raw_file": "data/quran/en.pickthall.txt",
                "raw_sha256": sha256_bytes((REPO_ROOT / "data/quran/en.pickthall.txt").read_bytes()),
                "rights_review": "PENDING_COMMERCIAL_CLEARANCE",
                "version": "1",
            },
            {
                "collection": "bukhari",
                "column": 3,
                "distribution_targets": ["cli", "mcp", "wasm", "offline-html", "extension"],
                "edition_id": HADITH_EDITIONS["bukhari"],
                "kind": "primary_arabic",
                "license": "Public Domain classical Arabic + The Unlicense",
                "locale": "ar",
                "numbering": "seq",
                "packed_asset": "crates/takhrij-core/assets/sahih_hadith.tsv.zlib",
                "packed_sha256": hadith_packed_sha,
                "provider": "fawazahmed0/hadith-api@1",
                "raw_file": "data/hadith/ara-bukhari.min.json",
                "raw_sha256": "f887d8724f75fb6e1d5d29342a173af5346ad9b933173c85e6e3cb570063ea33",
                "rights_review": "APPROVED_PUBLIC_DOMAIN",
                "version": "1",
            },
            {
                "collection": "muslim",
                "column": 3,
                "distribution_targets": ["cli", "mcp", "wasm", "offline-html", "extension"],
                "edition_id": HADITH_EDITIONS["muslim"],
                "kind": "primary_arabic",
                "license": "Public Domain classical Arabic + The Unlicense",
                "locale": "ar",
                "numbering": "arabic",
                "packed_asset": "crates/takhrij-core/assets/sahih_hadith.tsv.zlib",
                "packed_sha256": hadith_packed_sha,
                "provider": "fawazahmed0/hadith-api@1",
                "raw_file": "data/hadith/ara-muslim.min.json",
                "raw_sha256": "2cb296f3455ff8a3da9f6a0ca3de75da675788b2fb446ad316df297838e48217",
                "rights_review": "APPROVED_PUBLIC_DOMAIN",
                "version": "1",
            },
            {
                "collection": "nawawi40",
                "column": 3,
                "distribution_targets": ["cli", "mcp", "wasm", "offline-html", "extension"],
                "edition_id": HADITH_EDITIONS["nawawi40"],
                "kind": "primary_arabic",
                "license": "Public Domain classical Arabic + The Unlicense",
                "locale": "ar",
                "numbering": "seq",
                "packed_asset": "crates/takhrij-core/assets/sahih_hadith.tsv.zlib",
                "packed_sha256": hadith_packed_sha,
                "provider": "fawazahmed0/hadith-api@1",
                "raw_file": "data/hadith/ara-nawawi.min.json",
                "raw_sha256": "862c35fbc6af4bc8c1e50e776d37b67a7f6720ee540b30d2747987ec22047b6b",
                "rights_review": "APPROVED_PUBLIC_DOMAIN",
                "version": "1",
            },
        ],
    }

    # Production review ledger: ALL real human reviews strictly PENDING / draft!
    # NEVER fabricate approvals.
    sys.path.insert(0, str(REPO_ROOT / "scripts"))
    from build_question_data import (  # noqa: PLC0415
        compute_claim_arabic_digest,
        compute_claim_locale_digest,
    )

    ev_by_claim_ar = {
        rec["claim_id"]: rec
        for rec in evidence_records
        if rec["role"] == "primary_arabic"
    }
    editions_by_id = {ed["edition_id"]: ed for ed in editions["editions"]}
    scopes_by_claim: dict[str, list[str]] = {}
    for sc in graph_scopes:
        for cid in sc["claim_ids"]:
            scopes_by_claim.setdefault(cid, []).append(sc["topic_id"])
    edges_by_claim: dict[str, list[tuple[str, str, str]]] = {}
    for e in graph_edges:
        rel, frm, to = e["relation"], e["from"], e["to"]
        key = (rel, frm, to)
        if rel in ("allows", "supports"):
            edges_by_claim.setdefault(to, []).append(key)
        elif rel in ("requires", "exception_to", "conflicts_with"):
            edges_by_claim.setdefault(frm, []).append(key)
            edges_by_claim.setdefault(to, []).append(key)

    pilot_set = set(lock["pilot_topics"])
    claim_scopes_path = OUT_DIR / "claim-scopes.json"
    claim_scope_by_id: dict[str, dict[str, Any]] = {}
    if claim_scopes_path.is_file():
        cs_doc = json.loads(claim_scopes_path.read_text(encoding="utf-8"))
        claim_scope_by_id = {r["claim_id"]: r for r in cs_doc.get("records", [])}

    prod_reviews: list[dict[str, Any]] = []
    dev_fixture_reviews: list[dict[str, Any]] = []

    for claim in graph_claims:
        cid = claim["claim_id"]
        tid = claim["topic_id"]
        ar_rec = ev_by_claim_ar.get(cid)
        ar_sha = (
            compute_claim_arabic_digest(
                claim,
                ar_rec,
                editions_by_id[ar_rec["edition_id"]],
                scopes_by_claim.get(cid, []),
                edges_by_claim.get(cid, []),
                claim_scope=claim_scope_by_id.get(cid),
            )
            if ar_rec
            else None
        )
        prod_reviews.append(
            {
                "author": "takhrij-seed-migration",
                "content_sha256": ar_sha,
                "history": [],
                "object_id": f"{cid}:arabic_anchor",
                "reason": "Awaiting independent scholarly verification of Arabic primary evidence span.",
                "record_id": f"prod-draft:{cid}:arabic_anchor",
                "reviewed_at": None,
                "reviewer": None,
                "role": "scholar",
                "status": "draft",
            }
        )
        for loc, text_map, loc_topics in [
            ("tr", tr_claims, tr_topics),
            ("en", PILOT_EN["claims"], PILOT_EN["topics"]),
            ("ar", PILOT_AR["claims"], PILOT_AR["topics"]),
        ]:
            txt = text_map.get(cid)
            prod_reviews.append(
                {
                    "author": "takhrij-seed-migration",
                    "content_sha256": (
                        compute_claim_locale_digest(
                            claim,
                            loc,
                            ar_sha,
                            txt,
                            loc_topics=loc_topics,
                            claim_scopes=scopes_by_claim.get(cid, []),
                        )
                        if txt
                        else None
                    ),
                    "history": [],
                    "object_id": f"{cid}:{loc}",
                    "reason": (
                        "Awaiting independent language and evidence review."
                        if txt
                        else "Not yet localized; awaiting translation and review."
                    ),
                    "record_id": f"prod-draft:{cid}:{loc}",
                    "reviewed_at": None,
                    "reviewer": None,
                    "role": "linguist",
                    "status": "draft",
                }
            )

        # Synthetic dev fixture overlay ONLY for the 12 pilot topics (35 claims x 3 locales)
        if tid in pilot_set:
            assert ar_rec is not None, f"pilot claim missing Arabic primary evidence: {cid}"
            dev_fixture_reviews.append(
                {
                    "author": "takhrij-seed-migration",
                    "content_sha256": ar_sha,
                    "history": [],
                    "object_id": f"{cid}:arabic_anchor",
                    "reason": "SYNTHETIC_DEV_FIXTURE_ONLY - NOT HUMAN SCHOLARLY APPROVAL",
                    "record_id": f"dev-fixture:{cid}:arabic_anchor",
                    "reviewed_at": "2026-12-14",
                    "reviewer": "synthetic-dev-fixture-scholar",
                    "role": "scholar",
                    "status": "approved",
                    "synthetic_dev_fixture": True,
                }
            )
            for loc, text_map, loc_topics in [
                ("tr", tr_claims, tr_topics),
                ("en", PILOT_EN["claims"], PILOT_EN["topics"]),
                ("ar", PILOT_AR["claims"], PILOT_AR["topics"]),
            ]:
                txt = text_map[cid]
                dev_fixture_reviews.append(
                    {
                        "author": "takhrij-seed-migration",
                        "content_sha256": compute_claim_locale_digest(
                            claim,
                            loc,
                            ar_sha,
                            txt,
                            loc_topics=loc_topics,
                            claim_scopes=scopes_by_claim.get(cid, []),
                        ),
                        "history": [],
                        "object_id": f"{cid}:{loc}",
                        "reason": "SYNTHETIC_DEV_FIXTURE_ONLY - NOT HUMAN LINGUISTIC APPROVAL",
                        "record_id": f"dev-fixture:{cid}:{loc}",
                        "reviewed_at": "2026-12-14",
                        "reviewer": f"synthetic-dev-fixture-linguist-{loc}",
                        "role": "linguist",
                        "status": "approved",
                        "synthetic_dev_fixture": True,
                    }
                )

    return {
        "legacy-map.json": {
            "base_commit": lock["base_commit"],
            "legacy_file_sha256": facts_sha,
            "lock_version": lock["lock_version"],
            "mappings": legacy_map,
            "statistics": stats,
        },
        "graph.json": {
            "claims": graph_claims,
            "edges": graph_edges,
            "pilot_topics": lock["pilot_topics"],
            "schema_version": 2,
            "scopes": graph_scopes,
            "topics": graph_topics,
        },
        "editions.json": editions,
        "evidence.json": {
            "records": evidence_records,
            "schema_version": 2,
        },
        "locales/tr.json": {
            "claims": tr_claims,
            "locale": "tr",
            "schema_version": 2,
            "topics": tr_topics,
        },
        "locales/en.json": {
            "claims": PILOT_EN["claims"],
            "locale": "en",
            "schema_version": 2,
            "topics": PILOT_EN["topics"],
        },
        "locales/ar.json": {
            "claims": PILOT_AR["claims"],
            "locale": "ar",
            "schema_version": 2,
            "topics": PILOT_AR["topics"],
        },
        "reviews/status.json": {
            "note": "Production review ledger. All human scholarly and linguistic approvals remain PENDING (status=draft) until independently reviewed.",
            "records": prod_reviews,
            "schema_version": 2,
        },
        "dev-fixture/reviews.json": {
            "note": "DEVELOPMENT TEST FIXTURE ONLY. Never bundled into production takhrij binaries, WASM, or offline HTML.",
            "records": dev_fixture_reviews,
            "schema_version": 2,
            "synthetic_dev_fixture": True,
        },
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Migrate facts.tr.json into canonical data/questions/")
    parser.add_argument(
        "--write",
        action="store_true",
        help="Write generated files to data/questions/ (default is read-only audit/compare)",
    )
    parser.add_argument(
        "--out-dir",
        default=str(OUT_DIR),
        help="Target directory (default: data/questions)",
    )
    args = parser.parse_args(argv)

    artifacts = build_migration()
    out_dir = pathlib.Path(args.out_dir)

    if args.write:
        for rel, data in sorted(artifacts.items()):
            dest = out_dir / rel
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_text(pretty_json(data), encoding="utf-8")
        print(
            f"OK: migrated 98 topics, 76 scopes, 1009 TR aliases, 192 claims, 152 sources -> {out_dir}"
        )
        return 0

    # Default read-only comparison mode: never mutates catalog.lock.json or data/questions/
    diffs = 0
    for rel, data in sorted(artifacts.items()):
        dest = out_dir / rel
        expected_text = pretty_json(data)
        if not dest.is_file():
            print(f"MISSING: {dest}", file=sys.stderr)
            diffs += 1
            continue
        actual_text = dest.read_text(encoding="utf-8")
        if actual_text != expected_text:
            print(f"DIFF: {dest}", file=sys.stderr)
            diffs += 1
    if diffs:
        print(f"AUDIT FAILED: {diffs} file(s) differ from lock-verified migration.", file=sys.stderr)
        return 1
    print("AUDIT OK: data/questions/ matches catalog.lock.json (98 topics, 76 scopes, 192 claims, 152 sources).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
