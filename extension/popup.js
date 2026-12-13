import init, { verify_text } from "./pkg/takhrij_wasm.js";

let lang = (typeof navigator !== "undefined" && navigator.language?.toLowerCase().startsWith("tr")) ? "tr" : "en";
let ready = false;
const $ = (id) => document.getElementById(id);
const esc = (s) =>
  String(s ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");

const SAMPLES = {
  corrupt: {
    en: "Sahih al-Bukhari 7842: الله لا اله الا هو العزيز الحكيم",
    tr: "Sahih-i Buhari 7842: الله لا اله الا هو العزيز الحكيم",
  },
  hoax: {
    en: "Whoever informs someone first about Ramadan, Hellfire becomes forbidden for them.",
    tr: "Ramazan'ın başladığını ilk müjdeleyene cehennem ateşi haramdır.",
  },
  valid: {
    en: "Quran 2:255: اللَّهُ لَا إِلَٰهَ إِلَّا هُوَ الْحَيُّ الْقَيُّومُ",
    tr: "Bakara 2:255: اللَّهُ لَا إِلَٰهَ إِلَّا هُوَ الْحَيُّ الْقَيُّومُ",
  },
};

function applyLocale() {
  document.querySelectorAll(".lang button").forEach((x) => {
    x.classList.toggle("active", x.dataset.lang === lang);
  });
  $("go").textContent = lang === "tr" ? "Doğrula" : "Verify";
  $("txt").placeholder =
    lang === "tr"
      ? "Doğrulamak istediğiniz ayet, dua, hadis veya mesajı yapıştırın..."
      : "Paste any Quran verse, hadith quote, citation, or forwarded prayer to verify offline...";
  $("foot-note").textContent =
    lang === "tr" ? "%100 yerel · 0 ağ isteği" : "100% local · 0 network calls";
  const btns = document.querySelectorAll(".sample-btn");
  if (btns.length >= 3) {
    btns[0].textContent = lang === "tr" ? "Örnek: Buhârî 7842 + 2:255" : "Sample: Bukhari 7842 + 2:255";
    btns[1].textContent = lang === "tr" ? "Örnek: Ramazan zincir mesajı" : "Sample: Ramadan hoax";
    btns[2].textContent = lang === "tr" ? "Örnek: Sahih 2:255" : "Sample: Valid 2:255";
  }
}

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
    const elapsed = performance.now() - t0;
    const ms = elapsed < 0.05 ? "< 0.1 ms" : `${elapsed.toFixed(2)} ms`;
    $("st").textContent = `${verdictLabel(rep.verdict)} · ${ms} (offline)`;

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
        const arabicClip = d.canonical_arabic
          ? d.canonical_arabic.length > 340
            ? d.canonical_arabic.slice(0, 340).replace(/\s+\S*$/, "") + "…"
            : d.canonical_arabic
          : "";
        return `<div class="card ${esc(d.severity)}">
          <div class="card-head"><span class="code">${esc(d.code)}</span> <strong>${esc(title)}</strong></div>
          <div class="small">${esc(msg)}</div>
          ${arabicClip ? `<div class="ar">${esc(arabicClip)}</div>` : ""}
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
    applyLocale();
    run();
  });
});

document.querySelectorAll(".sample-btn").forEach((b) => {
  b.addEventListener("click", () => {
    const key = b.dataset.sample;
    if (SAMPLES[key]) {
      $("txt").value = SAMPLES[key][lang] || SAMPLES[key].en;
      run();
    }
  });
});

$("go").addEventListener("click", run);

applyLocale();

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
