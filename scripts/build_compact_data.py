#!/usr/bin/env python3
"""
Builds compact, lossless, SHA-256-verified assets for takhrij-core from:
  1. Verbatim Tanzil Quran Uthmani + Pickthall EN + Elmalili TR (6,236 verses)
  2. Lossless public-domain classical Arabic Hadith records (Sahih al-Bukhari,
     Sahih Muslim, Forty Hadith of al-Nawawi — 14,982 complete records via
     fawazahmed0/hadith-api@1 The Unlicense), preserving BOTH `hadithnumber`
     and `arabicnumber` as exact strings with zero truncation.
"""

from __future__ import annotations

import hashlib
import json
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
QURAN_DIR = ROOT / "data" / "quran"
HADITH_DIR = ROOT / "data" / "hadith"
ASSETS_DIR = ROOT / "crates" / "takhrij-core" / "assets"

EXPECTED_QURAN_SHA256 = {
    "quran-uthmani.txt": "bf4f57b968d03f4131c070b1e285da9be0e0a108a21c910e872801ca273312c8",
    "en.pickthall.txt": "4aabbfa9d96796f5a6b0217d2c39dce1a3084f772bf6f2650e37082a774e3cc7",
    "tr.yazir.txt": "4c9a6bea6a1a093dde296c60fe22b7c5c06cdaedf808fb052c0589bd9910f926",
}

EXPECTED_HADITH_SHA256 = {
    "ara-bukhari.min.json": "f887d8724f75fb6e1d5d29342a173af5346ad9b933173c85e6e3cb570063ea33",
    "ara-muslim.min.json": "2cb296f3455ff8a3da9f6a0ca3de75da675788b2fb446ad316df297838e48217",
    "ara-nawawi.min.json": "862c35fbc6af4bc8c1e50e776d37b67a7f6720ee540b30d2747987ec22047b6b",
}


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def escape_tsv(s: str) -> str:
    return (
        s.replace("\\", "\\\\")
        .replace("\t", "\\t")
        .replace("\r", "\\r")
        .replace("\n", "\\n")
    )


def format_num_str(val: object) -> str:
    if val is None:
        return ""
    if isinstance(val, bool):
        return ""
    if isinstance(val, int):
        return str(val)
    if isinstance(val, float):
        if val.is_integer():
            return str(int(val))
        return format(val, "g")
    s = str(val).strip()
    return s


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
    for fname, expected in EXPECTED_QURAN_SHA256.items():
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
        actual = sha256_file(fpath)
        expected = EXPECTED_HADITH_SHA256[fname]
        assert actual == expected, f"SHA-256 mismatch for {fname}: {actual} != {expected}"

        data = json.loads(fpath.read_text(encoding="utf-8"))
        count = 0
        for h in data.get("hadiths", []):
            raw_txt = h.get("text")
            if not raw_txt or not raw_txt.strip():
                continue
            hadith_num = format_num_str(h.get("hadithnumber"))
            arabic_num = format_num_str(h.get("arabicnumber"))
            if not hadith_num and not arabic_num:
                continue
            lines.append(
                f"{coll}\t{escape_tsv(hadith_num)}\t{escape_tsv(arabic_num)}\t{escape_tsv(raw_txt)}"
            )
            count += 1
        counts[coll] = count

    raw_bytes = ("\n".join(lines) + "\n").encode("utf-8")
    compressed = zlib.compress(raw_bytes, level=9)
    ASSETS_DIR.mkdir(parents=True, exist_ok=True)
    out = ASSETS_DIR / "sahih_hadith.tsv.zlib"
    out.write_bytes(compressed)
    print(
        f"Built {out.relative_to(ROOT)}: {len(lines)} lossless hadiths {counts} | "
        f"raw={len(raw_bytes)/1024:.1f} KB | zlib={len(compressed)/1024:.1f} KB | "
        f"sha256={hashlib.sha256(compressed).hexdigest()}"
    )


if __name__ == "__main__":
    build_compressed_quran()
    build_compressed_sahih_hadith()
