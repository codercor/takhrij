import init, { verify_text } from "./pkg/takhrij_wasm.js";

let lang = "tr";
let ready = false;
const $ = (id) => document.getElementById(id);
const esc = (s) =>
  String(s ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");

function verdictLabel(verdict) {
  const tr = {
    verified: "DOĞRULANDI",
    partially_verified: "KISMEN DOĞRULANDI",
    flagged: "HATALI / UYDURMA",
    caution: "UYARI / DİKKAT",
    suggested_match: "FONETİK ÖNERİ",
    personal_or_unattributed: "ŞAHSİ / NİSPETSİZ",
  };
  const en = {
    verified: "VERIFIED",
    partially_verified: "PARTIALLY VERIFIED",
    flagged: "FLAGGED",
    caution: "CAUTION",
    suggested_match: "SUGGESTED MATCH",
    personal_or_unattributed: "PERSONAL / UNATTRIBUTED",
  };
  return (lang === "tr" ? tr : en)[verdict] || String(verdict).toUpperCase();
}

function run() {
  if (!ready) return;
  const text = $("txt").value.trim();
  if (!text) {
    $("st").textContent = lang === "tr" ? "WASM Hazır (çevrimdışı)" : "WASM Ready (offline)";
    $("out").innerHTML = "";
    return;
  }
  try {
    const t0 = performance.now();
    const rep = verify_text(text);
    const ms = (performance.now() - t0).toFixed(2);
    $("st").textContent = `${verdictLabel(rep.verdict)} · ${ms}ms (offline)`;

    if (!rep.diagnostics.length) {
      $("out").innerHTML = `<div class="card"><div class="small">${
        lang === "tr"
          ? "Uydurma iddia veya geçersiz atıf bulunmadı."
          : "No fabrication or invalid citation detected."
      }</div></div>`;
      return;
    }

    $("out").innerHTML = rep.diagnostics
      .map((d) => {
        const title = lang === "tr" && d.title_tr ? d.title_tr : d.title;
        const msg = lang === "tr" ? d.message_tr : d.message_en;
        const sug = lang === "tr" ? d.suggestion_tr || d.suggestion_en : d.suggestion_en;
        return `<div class="card ${esc(d.severity)}">
          <div><span class="code">${esc(d.code)}</span> <strong>${esc(title)}</strong></div>
          <div class="small">${esc(msg)}</div>
          ${d.canonical_arabic ? `<div class="ar">${esc(d.canonical_arabic.slice(0, 260))}${d.canonical_arabic.length > 260 ? "…" : ""}</div>` : ""}
          ${sug ? `<div class="small">${esc(sug)}</div>` : ""}
        </div>`;
      })
      .join("");
  } catch (err) {
    $("st").textContent = lang === "tr" ? "Doğrulama hatası" : "Verification error";
    $("out").innerHTML = `<div class="card error"><div class="small">${esc(err)}</div></div>`;
  }
}

document.querySelectorAll(".lang button").forEach((b) => {
  b.addEventListener("click", () => {
    lang = b.dataset.lang;
    document.querySelectorAll(".lang button").forEach((x) => x.classList.remove("active"));
    b.classList.add("active");
    $("go").textContent = lang === "tr" ? "Doğrula" : "Verify";
    run();
  });
});

$("go").addEventListener("click", run);

(async () => {
  try {
    await init();
    ready = true;
    $("st").textContent = lang === "tr" ? "WASM Hazır (çevrimdışı)" : "WASM Ready (offline)";
    if (typeof chrome !== "undefined" && chrome.storage?.local) {
      const params = new URLSearchParams(window.location.search);
      const pendingKey = params.get("pending") || "pendingText";
      const data = await chrome.storage.local.get(pendingKey);
      if (data[pendingKey]) {
        $("txt").value = data[pendingKey];
        await chrome.storage.local.remove(pendingKey);
        run();
      }
    }
  } catch (err) {
    $("st").textContent = "WASM failed to initialize";
    $("out").innerHTML = `<div class="card error"><div class="small">${esc(err)}</div></div>`;
  }
})();
