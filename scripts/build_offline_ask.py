"""Pack the local web/pkg WASM build and trilingual (TR/EN/AR) V2 UI into one zero-network offline HTML file."""

import base64
import hashlib
import html
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WEB = ROOT / "web"
OUTPUT = ROOT / "target" / "takhrij-cevrimdisi.html"
PROD_MANIFEST = ROOT / "crates" / "takhrij-core" / "assets" / "questions" / "manifest.json"
RE_BUNDLE_SHA_IN_LICENSES = re.compile(r"`bundle_sha256`:\s*`([0-9a-f]{64})`")


def encoded(path: str) -> str:
    return base64.b64encode((WEB / path).read_bytes()).decode("ascii")


def replace_once(text: str, marker: str, replacement: str) -> str:
    if text.count(marker) != 1:
        raise ValueError(f"Update the offline builder for changed template marker {marker!r}")
    return text.replace(marker, replacement)


def verify_manifest_and_licenses() -> str:
    if not PROD_MANIFEST.is_file():
        raise FileNotFoundError(f"Missing production manifest: {PROD_MANIFEST}")
    actual_sha = hashlib.sha256(PROD_MANIFEST.read_bytes()).hexdigest()
    licenses_text = (ROOT / "DATA_LICENSES.md").read_text(encoding="utf-8")
    matches = RE_BUNDLE_SHA_IN_LICENSES.findall(licenses_text)
    if matches != [actual_sha]:
        raise ValueError(
            f"DATA_LICENSES.md bundle_sha256 mismatch: found {matches!r}, expected {[actual_sha]!r}. "
            "Follow strict build order: data bundle -> DATA_LICENSES.md & sync -> WASM -> offline HTML."
        )
    wasm_path = WEB / "pkg" / "takhrij_wasm_bg.wasm"
    if not wasm_path.is_file():
        raise FileNotFoundError(f"Missing WASM build: {wasm_path}")
    return actual_sha


def build() -> None:
    actual_bundle_sha = verify_manifest_and_licenses()
    page = (WEB / "ask.html").read_text(encoding="utf-8")
    script = (WEB / "ask.js").read_text(encoding="utf-8")
    css = (WEB / "ask.css").read_text(encoding="utf-8")

    # A file:// page must not fetch neighboring modules, WASM, fonts, or external assets.
    script = replace_once(
        script,
        "./pkg/takhrij_wasm.js",
        "data:text/javascript;base64," + encoded("pkg/takhrij_wasm.js"),
    )
    script = replace_once(
        script,
        "await init();",
        'const bytes = atob(document.getElementById("wasm").textContent.trim());\n'
        '  await init({ module_or_path: Uint8Array.from(bytes, c => c.charCodeAt(0)) });',
    )
    script += """
document.querySelector('a[href="#check"]')?.addEventListener('click', () => {
  document.getElementById("check").open = true;
});
"""
    page = page.replace("favicon.svg", "data:image/svg+xml;base64," + encoded("favicon.svg"))
    page = replace_once(page, 'href="./?lang=tr"', 'href="#question"')
    page = replace_once(page, 'href="./?lang=tr#verify"', 'href="#check"')
    page = replace_once(page, '<link rel="stylesheet" href="ask.css">', f"<style>{css}</style>")
    page = replace_once(page, '<script type="module" src="ask.js"></script>', "")
    notices = "\n\n".join(
        (ROOT / path).read_text(encoding="utf-8") for path in ("LICENSE", "DATA_LICENSES.md")
    )
    page = replace_once(
        page,
        "</footer>",
        '<details><summary>Kaynaklar ve lisanslar / Sources &amp; Licenses</summary>'
        '<pre dir="ltr" style="white-space:pre-wrap">' + html.escape(notices) + "</pre></details></footer>",
    )
    page = replace_once(
        page,
        "</body>",
        '<script type="application/octet-stream" id="wasm">'
        + encoded("pkg/takhrij_wasm_bg.wasm")
        + '</script>\n<script type="module">'
        + script
        + "</script>\n</body>",
    )
    # Final post-render assertion: embedded notice inside HTML carries exact live manifest SHA-256
    if actual_bundle_sha not in page:
        raise ValueError(
            f"Built HTML does not contain current production manifest bundle_sha256={actual_bundle_sha}"
        )
    OUTPUT.parent.mkdir(exist_ok=True)
    OUTPUT.write_text(page, encoding="utf-8")
    print(f"{OUTPUT} (verified bundle_sha256={actual_bundle_sha})")


if __name__ == "__main__":
    build()
