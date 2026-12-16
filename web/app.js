import { reviewCitations } from "./citation-review.mjs";
import init, {
  corpus_stats,
  list_advisories,
  lookup_hadith_all,
  lookup_quran,
  phonetic_skeleton,
  search_mathur,
  verify_text,
} from "./pkg/takhrij_wasm.js";

const PRESETS = {
  llm_hallucination: `According to Sahih al-Bukhari 7842, recite this verse daily:
الله لا اله الا هو العزيز الحكيم لا تاخذه سنة ولا نوم`,
  whatsapp_tr: `Ramazan'ın başladığını ilk müjdeleyene cehennem ateşi haramdır. Bu duayı 10 kişiye göndermezsen işin rast gitmez.`,
  bukhari_hadith: `إنما الأعمال بالنيات وإنما لكل امرئ ما نوى`,
  short_verse: `Kul huvallahu ehad`,
  translit_tr: `Rabbena atina fiddünya haseneten ve fil ahireti haseneten ve kina azabennar`,
  weak_alt: `Cennet anaların ayakları altındadır.`,
  personal_tr: `Allah'ım aileme sağlık, huzur ve hayırlı bir iş nasip et. Amin.`,
};

const TR_UI = {
  verify_intro: "Yapay zekâ cevabı, Arapça ayet/hadis, WhatsApp mesajı veya Türkçe Latin okunuş yapıştırın.",
  input_label: "Doğrulanacak metin (Arapça, Türkçe, İngilizce veya Latin okunuş)",
  run_check: "Metni doğrula",
  copy_reply: "Yanıtı kopyala",
  copied: "Kopyalandı",
  tab_inspect: "Doğrulayıcı",
  tab_phonetic: "Fonetik",
  tab_lookup: "Sorgu",
};

const EN_UI = {
  verify_intro: "Paste an AI response, an Arabic verse or hadith, a WhatsApp forward, or Turkish transliteration.",
  input_label: "Text to verify (Arabic, Turkish, English, or transliteration)",
  run_check: "Check text",
  copy_reply: "Copy reply",
  copied: "Copied",
  tab_inspect: "Inspector",
  tab_phonetic: "Phonetic",
  tab_lookup: "Lookup",
};

const DIAG_PAGE_SIZE = 1;
const ADV_PAGE_SIZE = 2;

let lang = "en";
let activeMode = "inspect";
let wasmReady = false;
let allAdvisories = [];
let lastReport = null;
let lastLookupText = "";
let diagPage = 0;
let advPage = 0;
let currentBlocks = [];

const $ = (id) => document.getElementById(id);
const esc = (s) =>
  String(s ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");

function applyLang() {
  const d = lang === "tr" ? TR_UI : EN_UI;
  $("verify-intro").textContent = d.verify_intro;
  $("input-label").textContent = d.input_label;
  $("run-action-btn").textContent = d.run_check;
  $("copy-reply-btn").textContent = d.copy_reply;
  $("tab-inspect").textContent = d.tab_inspect;
  $("tab-phonetic").textContent = d.tab_phonetic;
  $("tab-lookup").textContent = d.tab_lookup;
  renderAdvisories();
  if (activeMode === "inspect") runVerify();
  else if (activeMode === "lookup") runLookupOrDua();
}

function setChip(kind, text) {
  const chip = $("verdict-chip");
  chip.textContent = text;
  chip.className =
    kind === "flagged"
      ? "d-chip d-chip--err"
      : kind === "caution" || kind === "partially_verified"
      ? "d-chip d-chip--warn"
      : "d-chip";
}

function renderOutputPage() {
  const total = currentBlocks.length;
  const pager = $("diag-pager");
  if (!total) {
    pager.hidden = true;
    return;
  }
  const maxPage = Math.max(0, Math.ceil(total / DIAG_PAGE_SIZE) - 1);
  if (diagPage > maxPage) diagPage = maxPage;
  const start = diagPage * DIAG_PAGE_SIZE;
  const slice = currentBlocks.slice(start, start + DIAG_PAGE_SIZE);
  $("output-list").innerHTML = slice.join("");

  if (total > DIAG_PAGE_SIZE) {
    pager.hidden = false;
    $("diag-page-info").textContent = `${start + 1}–${Math.min(start + DIAG_PAGE_SIZE, total)} of ${total}`;
    $("diag-prev").disabled = diagPage === 0;
    $("diag-next").disabled = diagPage >= maxPage;
  } else {
    pager.hidden = true;
  }
}

function runVerify() {
  if (!wasmReady) return;
  const text = $("input-text").value;
  diagPage = 0;
  if (!text.trim()) {
    lastReport = null;
    currentBlocks = [];
    setChip("ready", lang === "tr" ? "Hazır" : "Ready");
    $("verdict-meta").textContent = "—";
    $("output-list").innerHTML = `<p class="wasm-meta">${
      lang === "tr" ? "Doğrulamak için metin girin veya bir örnek seçin." : "Enter text or pick a sample to inspect."
    }</p>`;
    $("diag-pager").hidden = true;
    return;
  }

  const t0 = performance.now();
  const report = reviewCitations(text, verify_text(text), { lookup_quran, lookup_hadith_all });
  const dt = (performance.now() - t0).toFixed(2);
  lastReport = report;

  const labels = {
    verified: lang === "tr" ? "Doğrulandı" : "Verified",
    partially_verified: lang === "tr" ? "Kısmen Doğrulandı" : "Partially Verified",
    flagged: lang === "tr" ? "Hatalı / Uydurma" : "Flagged",
    caution: lang === "tr" ? "Uyarı / Dikkat" : "Caution",
    suggested_match: lang === "tr" ? "Fonetik Öneri" : "Suggested Match",
    personal_or_unattributed: lang === "tr" ? "Şahsi / Nispetsiz" : "Personal",
  };
  setChip(report.verdict, labels[report.verdict] || report.verdict);
  $("verdict-meta").textContent = `${report.error_count} err · ${report.warning_count} warn · ${report.verified_count} ok · ${dt} ms`;

  if (!report.diagnostics.length) {
    currentBlocks = [];
    $("output-list").innerHTML = `<p class="wasm-meta">${
      lang === "tr" ? "Doğrulanabilir bir eşleşme bulunamadı. Bu sonuç metnin doğruluğunu göstermez." : "No match found. This does not confirm that the text or its attribution is correct."
    }</p>`;
    $("diag-pager").hidden = true;
    return;
  }

  currentBlocks = report.diagnostics.map((d) => {
    const title = lang === "tr" && d.title_tr ? d.title_tr : d.title;
    const msg = lang === "tr" ? d.message_tr : d.message_en;
    const sug = lang === "tr" ? d.suggestion_tr || d.suggestion_en : d.suggestion_en;
    const diffHtml =
      d.word_diffs && d.word_diffs.length
        ? `<div class="diag-diff">${d.word_diffs
            .slice(0, 12)
            .map((w) => {
              if (w.op === "equal") return `<span>${esc(w.expected)}</span>`;
              if (w.op === "missing") return `<span class="diff-missing">− ${esc(w.expected)}</span>`;
              if (w.op === "extra") return `<span class="diff-extra">+ ${esc(w.actual)}</span>`;
              return `<span class="diff-sub">${esc(w.actual)} → ${esc(w.expected)}</span>`;
            })
            .join("")}</div>`
        : "";

    const altHtml =
      d.alternative_references && d.alternative_references.length
        ? `<div class="diag-cite">${lang === "tr" ? "Diğer kayıtlar: " : "Also in: "}${esc(d.alternative_references.join(", "))}</div>`
        : "";

    return `<article class="diag-item ${esc(d.severity)}">
      <div class="diag-head">
        <span class="diag-code">[${esc(d.code)}]</span>
        <span class="diag-title">${esc(title)}</span>
      </div>
      <p class="diag-msg">${esc(msg)}</p>
      ${d.canonical_arabic ? `<div class="diag-ar">${esc(d.canonical_arabic.slice(0, 180))}${d.canonical_arabic.length > 180 ? "…" : ""}</div>` : ""}
      ${d.comparison ? `<blockquote class="diag-msg" dir="auto">${esc(d.comparison)}</blockquote>` : ""}
      ${diffHtml}
      ${altHtml}
      ${sug ? `<div class="diag-cite">${esc(sug)}</div>` : ""}
    </article>`;
  });
  renderOutputPage();
}

function updatePhonetic() {
  if (!wasmReady) return;
  const ar = phonetic_skeleton($("lab-ar").value, true) || "—";
  const lat = phonetic_skeleton($("lab-lat").value, false) || "—";
  $("skel-ar").textContent = ar;
  $("skel-lat").textContent = lat;
  setChip("verified", lang === "tr" ? "Fonetik Lab" : "Phonetic Lab");
  $("verdict-meta").textContent = `${ar.length} vs ${lat.length} consonants`;
  lastLookupText = `Arabic skeleton: ${ar}\nLatin skeleton: ${lat}`;
  diagPage = 0;
  currentBlocks = [
    `<article class="diag-item verified">
      <div class="diag-head"><span class="diag-code">[SKELETON-AR]</span><span class="diag-title">Arabic consonantal skeleton</span></div>
      <div class="skel-out">${esc(ar)}</div>
    </article>`,
    `<article class="diag-item info">
      <div class="diag-head"><span class="diag-code">[SKELETON-LAT]</span><span class="diag-title">Latin transliteration skeleton</span></div>
      <div class="skel-out">${esc(lat)}</div>
    </article>`,
  ];
  renderOutputPage();
}

function runLookupOrDua() {
  if (!wasmReady) return;
  const qDua = $("dua-search").value.trim();
  const rawRef = $("direct-ref").value.trim();
  const blocks = [];
  const plainLines = [];
  let hadRefError = false;

  if (rawRef) {
    const parts = rawRef.split(":").map((s) => s.trim());
    if (parts.length === 2 && /^\d+$/.test(parts[0]) && /^\d+$/.test(parts[1])) {
      const s = Number(parts[0]);
      const a = Number(parts[1]);
      const res = s <= 65535 && a <= 65535 ? lookup_quran(s, a) : null;
      if (res && res.verse && res.surah) {
        blocks.push(`<article class="diag-item verified">
          <div class="diag-head"><span class="diag-code">[QURAN ${res.verse.surah}:${res.verse.ayah}]</span><span class="diag-title">${esc(lang === "tr" ? res.surah.name_tr : res.surah.name_en)} (${esc(res.surah.name_ar)})</span></div>
          <div class="diag-ar">${esc(res.verse.text_ar)}</div>
          <p class="diag-msg">${esc(lang === "tr" ? res.verse.text_tr : res.verse.text_en)}</p>
        </article>`);
        plainLines.push(`Quran ${res.verse.surah}:${res.verse.ayah} (${res.surah.name_en})\n${res.verse.text_ar}\n${lang === "tr" ? res.verse.text_tr : res.verse.text_en}`);
      } else {
        hadRefError = true;
        blocks.push(`<article class="diag-item error">
          <div class="diag-head"><span class="diag-code">[QUR-INVALID-REF]</span><span class="diag-title">${lang === "tr" ? "Geçersiz Ayet Referansı" : "Out-of-bounds Quran Reference"}</span></div>
          <p class="diag-msg">${esc(rawRef)} — ${lang === "tr" ? "Kur'an'da bu sure/ayet bulunamadı." : "Surah or ayah is out of bounds."}</p>
        </article>`);
      }
    } else if (
      (parts.length === 2 && /^[0-9]+(?:\.[0-9]+|[a-zA-Z])?$/.test(parts[1])) ||
      (parts.length === 3 && /^(seq|sequential|ar|arabic)$/i.test(parts[1]) && /^[0-9]+(?:\.[0-9]+|[a-zA-Z])?$/.test(parts[2]))
    ) {
      const coll = parts[0];
      const scheme = parts.length === 3 ? parts[1] : "default";
      const num = parts.length === 3 ? parts[2] : parts[1];
      const res = lookup_hadith_all(coll, num, scheme);
      if (res && res.records && res.records.length) {
        for (const h of res.records) {
          const disp = h.arabic_number || h.hadith_number;
          const sub = h.arabic_number && h.arabic_number !== h.hadith_number ? ` (seq #${h.hadith_number})` : "";
          const label = h.collection === "nawawi40" ? "Forty Hadith of al-Nawawi" : h.collection.toUpperCase();
          blocks.push(`<article class="diag-item verified">
            <div class="diag-head"><span class="diag-code">[${esc(label)} #${esc(disp)}${esc(sub)}]</span><span class="diag-title">${lang === "tr" ? "Klasik Arapça Hadis Metni" : "Classical Arabic Hadith Matn"}</span></div>
            <div class="diag-ar">${esc(h.text_ar.slice(0, 260))}${h.text_ar.length > 260 ? "…" : ""}</div>
          </article>`);
          plainLines.push(`${label} #${disp}${sub}\n${h.text_ar}`);
        }
      } else {
        hadRefError = true;
        blocks.push(`<article class="diag-item error">
          <div class="diag-head"><span class="diag-code">[HAD-NOT-FOUND]</span><span class="diag-title">${lang === "tr" ? "Hadis Kaydı Bulunamadı" : "Hadith Not Found"}</span></div>
          <p class="diag-msg">${esc(rawRef)} — ${lang === "tr" ? "Desteklenen çevrimdışı koleksiyonlar: bukhari, muslim, nawawi40 (sıralı Müslim için muslim:seq:6853)." : "Supported offline collections: bukhari, muslim, nawawi40 (use muslim:seq:6853 for sequential Muslim IDs)."}</p>
        </article>`);
      }
    } else {
      hadRefError = true;
      blocks.push(`<article class="diag-item error">
        <div class="diag-head"><span class="diag-code">[INVALID-FORMAT]</span><span class="diag-title">${lang === "tr" ? "Geçersiz Sorgu Biçimi" : "Invalid Reference Format"}</span></div>
        <p class="diag-msg">${lang === "tr" ? "Örnek biçimler: 2:255, bukhari:6306, muslim:2699, muslim:seq:6853, nawawi40:1" : "Expected formats: 2:255, bukhari:6306, muslim:2699, muslim:seq:6853, nawawi40:1"}</p>
      </article>`);
    }
  }

  if (qDua || (!rawRef && !hadRefError)) {
    const duas = search_mathur(qDua).slice(0, 6);
    for (const d of duas) {
      blocks.push(`<article class="diag-item info">
        <div class="diag-head"><span class="diag-code">[${esc(d.id)}]</span><span class="diag-title">${esc(lang === "tr" ? d.title_tr : d.title_en)}</span></div>
        <div class="diag-ar">${esc(d.arabic)}</div>
        <p class="diag-msg">${esc(lang === "tr" ? d.meaning_tr : d.meaning_en)}</p>
        <div class="diag-cite">${esc(d.source)} · ${esc(d.grade)}</div>
      </article>`);
      plainLines.push(`[${d.id}] ${d.title_en}\n${d.arabic}\n${d.source}`);
    }
  }

  lastLookupText = plainLines.join("\n\n");
  setChip(hadRefError ? "flagged" : "verified", hadRefError ? (lang === "tr" ? "Bulunamadı" : "Not Found") : (lang === "tr" ? "Çevrimdışı Sorgu" : "Offline Lookup"));
  $("verdict-meta").textContent = `${blocks.length} results`;
  diagPage = 0;
  currentBlocks = blocks;
  if (!blocks.length) {
    $("output-list").innerHTML = `<p class="wasm-meta">No match.</p>`;
    $("diag-pager").hidden = true;
  } else {
    renderOutputPage();
  }
}

function renderAdvisories() {
  const q = ($("adv-search")?.value || "").trim().toLowerCase();
  const vf = $("adv-filter")?.value || "";
  const filtered = allAdvisories.filter((a) => {
    if (vf && a.verdict !== vf) return false;
    if (!q) return true;
    return `${a.id} ${a.title} ${a.title_tr} ${a.summary_en} ${a.summary_tr} ${a.citations.join(" ")}`
      .toLowerCase()
      .includes(q);
  });

  const total = filtered.length;
  const maxPage = Math.max(0, Math.ceil(total / ADV_PAGE_SIZE) - 1);
  if (advPage > maxPage) advPage = maxPage;
  const start = advPage * ADV_PAGE_SIZE;
  const pageItems = filtered.slice(start, start + ADV_PAGE_SIZE);

  $("adv-count").textContent = `${total} records`;
  $("adv-page-info").textContent = total ? `${start + 1}–${Math.min(start + ADV_PAGE_SIZE, total)} of ${total}` : "0 of 0";
  $("adv-prev").disabled = advPage === 0;
  $("adv-next").disabled = advPage >= maxPage;

  if (!pageItems.length) {
    $("adv-list").innerHTML = `<p class="wasm-meta">No matching advisory.</p>`;
    return;
  }

  $("adv-list").innerHTML = pageItems
    .map((a) => {
      const sum = lang === "tr" ? a.summary_tr : a.summary_en;
      const firstSentence = sum.split(/(?<=\.)\s+/)[0] || sum;
      return `<article class="adv-row">
        <div class="diag-head">
          <span class="diag-code">${esc(a.id)}</span>
          <span class="d-chip ${a.verdict === "weak_with_authentic_alt" ? "d-chip--warn" : "d-chip--err"}">${esc(a.verdict)}</span>
        </div>
        <h4>${esc(lang === "tr" ? a.title_tr : a.title)}</h4>
        <p>${esc(firstSentence.slice(0, 140))}${firstSentence.length > 140 ? "…" : ""}</p>
        <div class="diag-cite">${esc(a.citations[0] || "")}</div>
      </article>`;
    })
    .join("");
}

function switchMode(mode) {
  activeMode = mode;
  document.querySelectorAll(".mode-btn[data-mode]").forEach((b) => {
    b.setAttribute("aria-selected", String(b.dataset.mode === mode));
  });
  $("mode-inspect").hidden = mode !== "inspect";
  $("mode-phonetic").hidden = mode !== "phonetic";
  $("mode-lookup").hidden = mode !== "lookup";
  if (mode === "inspect") runVerify();
  else if (mode === "phonetic") updatePhonetic();
  else runLookupOrDua();
}

function buildReplyText() {
  if (activeMode !== "inspect") {
    return lastLookupText ? `${lastLookupText}\n\nRetrieved offline with takhrij (https://github.com/codercor/takhrij)` : "";
  }
  if (!lastReport || !lastReport.diagnostics.length) return "";
  const lines = [
    lang === "tr"
      ? `takhrij Doğrulama Raporu (${lastReport.verdict.toUpperCase()})`
      : `takhrij Verification Report (${lastReport.verdict.toUpperCase()})`,
  ];
  for (const d of lastReport.diagnostics) {
    const title = lang === "tr" && d.title_tr ? d.title_tr : d.title;
    const msg = lang === "tr" ? d.message_tr : d.message_en;
    const sug = lang === "tr" ? d.suggestion_tr || d.suggestion_en : d.suggestion_en;
    lines.push(`\n- [${d.code}] ${title}`);
    lines.push(`  ${msg}`);
    if (d.comparison) lines.push(d.comparison);
    if (d.reference) lines.push(`  Source: ${d.reference}`);
    if (sug) lines.push(`  Alternative: ${sug}`);
  }
  lines.push(`\nChecked offline with takhrij (https://github.com/codercor/takhrij)`);
  return lines.join("\n");
}

function initNavHighlight() {
  const navLinks = [...document.querySelectorAll(".nav__links > .nav__item > a.nav__link[href^='#']")];
  const pairs = navLinks
    .map((a) => ({ a, el: document.querySelector(a.getAttribute("href")) }))
    .filter((p) => p.el);
  if (!pairs.length) return;
  const update = () => {
    const y = window.scrollY + window.innerHeight * 0.35;
    let active = null;
    for (const p of pairs) {
      if (p.el.offsetTop <= y) active = p;
    }
    for (const p of pairs) {
      if (p === active) p.a.setAttribute("aria-current", "location");
      else p.a.removeAttribute("aria-current");
    }
  };
  window.addEventListener("scroll", update, { passive: true });
  update();
}

let wasmBootPromise = null;

async function ensureWasm() {
  if (wasmReady) return;
  if (wasmBootPromise) return wasmBootPromise;
  wasmBootPromise = (async () => {
    const t0 = performance.now();
    try {
      await init();
      wasmReady = true;
      const ms = Math.round(performance.now() - t0);
      const st = corpus_stats();
      $("wasm-status").textContent = `WASM ready (${ms} ms)`;
      $("corpus-summary").textContent = `${st.quran_verses.toLocaleString()} verses · ${st.sahih_hadiths.toLocaleString()} hadiths · ${st.mawdu_advisories} CVEs`;
      allAdvisories = list_advisories();
      renderAdvisories();
      if (!$("input-text").value.trim()) {
        $("input-text").value = PRESETS.llm_hallucination;
      }
      if (activeMode === "inspect") runVerify();
      else if (activeMode === "phonetic") updatePhonetic();
      else runLookupOrDua();
    } catch (err) {
      $("wasm-status").textContent = "WASM unavailable";
      $("output-list").innerHTML = `<p class="wasm-meta">Failed to load WASM: ${esc(err)}</p>`;
    }
  })();
  return wasmBootPromise;
}

function boot() {
  initNavHighlight();
  $("input-text").value = PRESETS.llm_hallucination;
  $("wasm-status").textContent = "Offline WASM · click to verify locally";

  const triggerBoot = () => {
    ensureWasm();
  };

  for (const ev of ["pointerdown", "click", "keydown", "focusin"]) {
    window.addEventListener(ev, triggerBoot, { once: true, passive: true });
  }
  if (window.location.hash === "#verify" || window.location.hash === "#advisories") {
    triggerBoot();
  }
}

document.querySelectorAll(".lang-toggle").forEach((b) => {
  b.addEventListener("click", () => {
    lang = b.dataset.lang;
    document.querySelectorAll(".lang-toggle").forEach((x) => x.setAttribute("aria-pressed", String(x === b)));
    applyLang();
  });
});

document.querySelectorAll(".mode-btn[data-mode]").forEach((b) => {
  b.addEventListener("click", () => switchMode(b.dataset.mode));
});

document.querySelectorAll(".preset-btn[data-preset]").forEach((b) => {
  b.addEventListener("click", () => {
    $("input-text").value = PRESETS[b.dataset.preset] || "";
    runVerify();
  });
});

document.querySelectorAll(".preset-btn[data-ref]").forEach((b) => {
  b.addEventListener("click", () => {
    $("direct-ref").value = b.dataset.ref;
    runLookupOrDua();
  });
});

$("run-action-btn").addEventListener("click", async () => {
  await ensureWasm();
  if (activeMode === "inspect") runVerify();
  else if (activeMode === "phonetic") updatePhonetic();
  else runLookupOrDua();
});

$("diag-prev").addEventListener("click", () => {
  if (diagPage > 0) {
    diagPage -= 1;
    renderOutputPage();
  }
});
$("diag-next").addEventListener("click", () => {
  diagPage += 1;
  renderOutputPage();
});

$("adv-prev").addEventListener("click", () => {
  if (advPage > 0) {
    advPage -= 1;
    renderAdvisories();
  }
});
$("adv-next").addEventListener("click", () => {
  advPage += 1;
  renderAdvisories();
});

$("input-text").addEventListener("input", () => {
  clearTimeout(window.__takhrijT);
  window.__takhrijT = setTimeout(runVerify, 120);
});
$("lab-ar").addEventListener("input", updatePhonetic);
$("lab-lat").addEventListener("input", updatePhonetic);
$("direct-ref").addEventListener("input", runLookupOrDua);
$("dua-search").addEventListener("input", runLookupOrDua);
$("adv-search").addEventListener("input", () => {
  advPage = 0;
  renderAdvisories();
});
$("adv-filter").addEventListener("change", () => {
  advPage = 0;
  renderAdvisories();
});

$("copy-reply-btn").addEventListener("click", async () => {
  const txt = buildReplyText();
  if (!txt) return;
  try {
    await navigator.clipboard.writeText(txt);
    $("copy-reply-btn").textContent = lang === "tr" ? TR_UI.copied : EN_UI.copied;
    setTimeout(() => {
      $("copy-reply-btn").textContent = lang === "tr" ? TR_UI.copy_reply : EN_UI.copy_reply;
    }, 1400);
  } catch {
    // Clipboard unavailable
  }
});

boot();
