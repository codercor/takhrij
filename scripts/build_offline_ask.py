"""Pack the local web/pkg WASM build and Turkish UI into one offline HTML file."""

import base64
import html
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WEB = ROOT / "web"
OUTPUT = ROOT / "target" / "takhrij-cevrimdisi.html"


def encoded(path):
    return base64.b64encode((WEB / path).read_bytes()).decode("ascii")


def replace_once(text, marker, replacement):
    if text.count(marker) != 1:
        raise ValueError(f"Update the offline builder for changed template marker {marker!r}")
    return text.replace(marker, replacement)


def build():
    page = (WEB / "ask.html").read_text(encoding="utf-8")
    script = (WEB / "ask.js").read_text(encoding="utf-8")
    css = (WEB / "ask.css").read_text(encoding="utf-8")
    # A file:// page must not fetch neighboring modules, WASM or other assets.
    script = replace_once(
        script, "./pkg/takhrij_wasm.js",
        "data:text/javascript;base64," + encoded("pkg/takhrij_wasm.js"),
    )
    script = replace_once(
        script, "await init();",
        'const bytes = atob(document.getElementById("wasm").textContent.trim());\n'
        '  await init({module_or_path: Uint8Array.from(bytes, c => c.charCodeAt(0))});',
    )
    script += """
document.querySelector('a[href="#check"]').addEventListener('click', () => {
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
        page, "</footer>",
        '<details><summary>Kaynaklar ve lisanslar</summary>'
        '<pre style="white-space:pre-wrap">' + html.escape(notices) + "</pre></details></footer>",
    )
    page = replace_once(
        page, "</body>",
        '<script type="application/octet-stream" id="wasm">'
        + encoded("pkg/takhrij_wasm_bg.wasm")
        + '</script>\n<script type="module">' + script + "</script>\n</body>",
    )
    OUTPUT.parent.mkdir(exist_ok=True)
    OUTPUT.write_text(page, encoding="utf-8")
    print(OUTPUT)


if __name__ == "__main__":
    build()
