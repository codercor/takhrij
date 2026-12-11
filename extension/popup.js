import init, { verify_text } from "./pkg/takhrij_wasm.js";

let lang = "tr";
let ready = false;
const $ = (id) => document.getElementById(id);
const esc = (s) => String(s ?? "").replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");

function run() {
  if (!ready) return;
  const text = $("txt").value.trim();
  if (!text) {
    $("out").innerHTML = "";
    return;
  }
  const t0 = performance.now();
  const rep = verify_text(text);
  const ms = (performance.now() - t0).toFixed(2);
  $("st").textContent = `${rep.verdict.toUpperCase()} · ${ms}ms (offline)`;

  if (!rep.diagnostics.length) {
    $("out").innerHTML = `<div class="card"><div class="small">${
      lang === "tr" ? "Uydurma iddia veya geçersiz atıf bulunmadı." : "No fabrication or invalid citation detected."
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
        ${d.canonical_arabic ? `<div class="ar">${esc(d.canonical_arabic)}</div>` : ""}
        ${sug ? `<div class="small">✅ ${esc(sug)}</div>` : ""}
      </div>`;
    })
    .join("");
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
  await init();
  ready = true;
  $("st").textContent = "WASM Hazır (offline)";
  if (typeof chrome !== "undefined" && chrome.storage?.local) {
    const data = await chrome.storage.local.get("pendingText");
    if (data.pendingText) {
      $("txt").value = data.pendingText;
      await chrome.storage.local.remove("pendingText");
      run();
    }
  }
})();
