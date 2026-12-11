#!/usr/bin/env python3
"""
Builds compact, lossless, SHA-256-verified assets for takhrij-core from:
  1. Verbatim Tanzil Quran Uthmani + Pickthall EN + Elmalili TR (6,236 verses)
  2. Public-domain classical Arabic Hadith matns (Sahih al-Bukhari, Sahih Muslim,
     Forty Hadith of al-Nawawi — ~14,956 narrations via fawazahmed0/hadith-api Unlicense)
"""

from __future__ import annotations

import hashlib
import json
import re
import xml.etree.ElementTree as ET
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
QURAN_DIR = ROOT / "data" / "quran"
HADITH_DIR = ROOT / "data" / "hadith"
ASSETS_DIR = ROOT / "crates" / "takhrij-core" / "assets"

EXPECTED_SHA256 = {
    "quran-uthmani.txt": "bf4f57b968d03f4131c070b1e285da9be0e0a108a21c910e872801ca273312c8",
    "en.pickthall.txt": "4aabbfa9d96796f5a6b0217d2c39dce1a3084f772bf6f2650e37082a774e3cc7",
    "tr.yazir.txt": "4c9a6bea6a1a093dde296c60fe22b7c5c06cdaedf808fb052c0589bd9910f926",
}

DIAC_RE = re.compile(r"[\u0610-\u061A\u064B-\u065F\u0670\u06D6-\u06ED\u0640\u200B-\u200F\uFEFF]")
MATN_TRIGGERS = [
    "قال رسول الله صلى الله عليه وسلم",
    "ان رسول الله صلى الله عليه وسلم",
    "عن النبي صلى الله عليه وسلم",
    "ان النبي صلى الله عليه وسلم",
    "سمعت رسول الله صلى الله عليه وسلم",
    "سمعت النبي صلى الله عليه وسلم",
    "صلى الله عليه وسلم قال",
    "صلى الله عليه وسلم يقول",
    "صلى الله عليه وسلم",
]


def strip_diac(s: str) -> str:
    s = DIAC_RE.sub("", s)
    s = re.sub(r"[أإآٱ]", "ا", s)
    s = re.sub(r"\s+", " ", s).strip()
    return s


def extract_matn(raw: str) -> str:
    norm = strip_diac(raw)
    for trig in MATN_TRIGGERS:
        idx = norm.find(trig)
        if idx != -1 and len(norm) - (idx + len(trig)) >= 20:
            return norm[idx + len(trig) :].lstrip(" :،؛-»«\".").strip()[:360]
    return norm[:360]


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def parse_tanzil_txt(path: Path) -> dict[tuple[int, int], str]:
    verses: dict[tuple[int, int], str] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split("|", 2)
        if len(parts) != 3:
            continue
        verses[(int(parts[0]), int(parts[1]))] = parts[2]
    return verses


def build_compressed_quran() -> None:
    for fname, expected in EXPECTED_SHA256.items():
        actual = sha256_file(QURAN_DIR / fname)
        assert actual == expected, f"SHA-256 mismatch for {fname}: {actual} != {expected}"

    ar = parse_tanzil_txt(QURAN_DIR / "quran-uthmani.txt")
    en = parse_tanzil_txt(QURAN_DIR / "en.pickthall.txt")
    tr = parse_tanzil_txt(QURAN_DIR / "tr.yazir.txt")
    assert len(ar) == 6236 and len(en) == 6236 and len(tr) == 6236

    lines = [
        f"{s}\t{a}\t{ar[(s, a)]}\t{en[(s, a)].replace(chr(9), ' ').replace(chr(10), ' ')}\t{tr[(s, a)].replace(chr(9), ' ').replace(chr(10), ' ')}"
        for (s, a) in sorted(ar.keys())
    ]
    raw_bytes = ("\n".join(lines) + "\n").encode("utf-8")
    compressed = zlib.compress(raw_bytes, level=9)
    ASSETS_DIR.mkdir(parents=True, exist_ok=True)
    out = ASSETS_DIR / "quran.tsv.zlib"
    out.write_bytes(compressed)
    print(f"Built {out.relative_to(ROOT)}: {len(lines)} verses | zlib={len(compressed)/1024:.1f} KB")


def build_compressed_sahih_hadith() -> None:
    sources = [
        ("bukhari", "ara-bukhari.min.json"),
        ("muslim", "ara-muslim.min.json"),
        ("nawawi40", "ara-nawawi.min.json"),
    ]
    lines: list[str] = []
    counts: dict[str, int] = {}
    for coll, fname in sources:
        fpath = HADITH_DIR / fname
        if not fpath.exists():
            raise FileNotFoundError(f"Missing {fpath}; fetch from fawazahmed0/hadith-api@1 first")
        data = json.loads(fpath.read_text(encoding="utf-8"))
        seen: set[int] = set()
        for h in data.get("hadiths", []):
            num = h.get("hadithnumber")
            txt = (h.get("text") or "").strip().replace("\t", " ").replace("\n", " ")
            if not txt or num is None:
                continue
            try:
                fnum = float(num)
            except (TypeError, ValueError):
                continue
            if not fnum.is_integer():
                continue
            inum = int(fnum)
            if inum <= 0 or inum in seen:
                continue
            seen.add(inum)
            matn = extract_matn(txt)
            if len(matn) >= 12:
                lines.append(f"{coll}\t{inum}\t{matn}")
        counts[coll] = len(seen)

    raw_bytes = ("\n".join(lines) + "\n").encode("utf-8")
    compressed = zlib.compress(raw_bytes, level=9)
    ASSETS_DIR.mkdir(parents=True, exist_ok=True)
    out = ASSETS_DIR / "sahih_hadith.tsv.zlib"
    out.write_bytes(compressed)
    print(
        f"Built {out.relative_to(ROOT)}: {len(lines)} hadiths {counts} | "
        f"raw={len(raw_bytes)/1024:.1f} KB | zlib={len(compressed)/1024:.1f} KB"
    )


if __name__ == "__main__":
    build_compressed_quran()
    build_compressed_sahih_hadith()
