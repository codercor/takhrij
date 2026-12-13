#!/usr/bin/env python3
"""Sync compiled JSON data snapshots and license notices into crates/takhrij-core/ and extension/."""

import json
import pathlib
import shutil
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
CORE_DIR = ROOT / "crates" / "takhrij-core"
ASSETS = CORE_DIR / "assets"
ASSETS.mkdir(parents=True, exist_ok=True)


def main() -> None:
    adv_files = sorted((ROOT / "data" / "advisories").glob("*.toml"))
    advisories = []
    for path in adv_files:
        raw = tomllib.loads(path.read_text(encoding="utf-8"))
        raw.setdefault("arabic_patterns", [])
        raw.setdefault("latin_patterns", [])
        raw.setdefault("keyword_groups", [])
        raw.setdefault("authentic_alternative_en", "")
        raw.setdefault("authentic_alternative_tr", "")
        raw.setdefault("authentic_ref", "")
        advisories.append(raw)
    (ASSETS / "advisories.json").write_text(
        json.dumps(advisories, ensure_ascii=False, separators=(",", ":")),
        encoding="utf-8",
    )

    mathur = tomllib.loads((ROOT / "data" / "mathur" / "core_duas.toml").read_text(encoding="utf-8"))
    for d in mathur["duas"]:
        d.setdefault("arabic", "")
        d.setdefault("occasion", [])
        d.setdefault("transliterations", [])
        d.setdefault("titles", [])
    (ASSETS / "core_duas.json").write_text(
        json.dumps(mathur["duas"], ensure_ascii=False, separators=(",", ":")),
        encoding="utf-8",
    )

    colls = tomllib.loads((ROOT / "data" / "citations" / "hadith_collections.toml").read_text(encoding="utf-8"))
    (ASSETS / "hadith_collections.json").write_text(
        json.dumps(colls["collections"], ensure_ascii=False, separators=(",", ":")),
        encoding="utf-8",
    )

    surah_meta = (ROOT / "data" / "quran" / "surah_meta.json").read_text(encoding="utf-8")
    (ASSETS / "surah_meta.json").write_text(surah_meta, encoding="utf-8")

    # Sync LICENSE & DATA_LICENSES.md into crate packages and browser extension so
    # standalone crates.io tarballs and extension ZIPs always carry full Tanzil attribution.
    for target_dir in [CORE_DIR, ROOT / "crates" / "takhrij-cli", ROOT / "extension"]:
        shutil.copyfile(ROOT / "DATA_LICENSES.md", target_dir / "DATA_LICENSES.md")
        if target_dir != ROOT / "extension":
            shutil.copyfile(ROOT / "LICENSE", target_dir / "LICENSE")

    print(
        f"Synced {len(advisories)} advisories, {len(mathur['duas'])} duas, "
        f"{len(colls['collections'])} collections, and license notices into {ASSETS}"
    )


if __name__ == "__main__":
    main()
