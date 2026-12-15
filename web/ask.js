const byId = (id) => document.getElementById(id);
const form = byId("ask-form");
const statusEl = byId("status");
const input = byId("question");
const engineModeSelect = byId("engine-mode");
const inLocaleSelect = byId("input-locale");
const outLocaleSelect = byId("output-locale");
const turnsEl = byId("turns");
const examplesEl = byId("examples");
const suggestionsEl = byId("suggestions");
const topicBtn = byId("topic");
const capEl = byId("capabilities");

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { fatal: true });

let uiLocale = "tr";
let previousTopic = null;
let previousTopicLabel = null;
let busy = false;
let wasmApi = null;
let bundleInfo = null;

const I18N = {
  tr: {
    dir: "ltr",
    title: "Takhrij · Kaynaklı sohbet (TR / EN / AR)",
    nav_verify: "Alıntı doğrula",
    hero_a: "Soru sor,",
    hero_b: "kaynağı oku.",
    scope: "Türkçe, İngilizce veya Arapça kaynak numarası sor, tam alıntı ara ya da soru yönelt. Her yanıt sürüm ve paket özetiyle çevrimdışı doğrulanabilir.",
    input_label: "Sorunu veya kaynak numarasını yaz",
    new_chat: "+ Yeni sohbet",
    in_locale_label: "Soru dili",
    out_locale_label: "Yanıt dili",
    engine_mode_label: "Motor modu",
    mode_v2: "V2 · Üç dilli üretim paketi (TR / EN / AR)",
    mode_v1: "Eski Türkçe v1 · 98 konu (dış incelemesiz)",
    legacy_badge: "Eski Türkçe v1 (dış uzman incelemesinden geçmemiş katalog)",
    topic_prefix: "Konu",
    send: "Gönder",
    loading: "Kaynaklar yükleniyor…",
    limitations: "Takhrij kişisel fetva vermez, yapay zekâ modeli kullanmaz ve verileri yalnızca cihazında işler. Sorular kalıcı olarak kaydedilmez ve URL'ye yazılmaz. Dışa aktardığın dosyalarda hassas kişisel bilgiler bulunabileceğini unutma.",
    import_summary: "Kayıtlı bir V2 raporunu çevrimdışı doğrula (JSON)",
    import_note: "İstek ve rapor JSON dosyalarını ayrı seç veya ham metni yapıştır. Ham JSON ayrıştırılmadan önce Rust çekirdeğinde yinelenen anahtarlara karşı denetlenir. Doğrulama (`verified`), dinî doğruluk veya ilmî onay değil yalnızca deterministik yeniden üretim ile kayıt/bölüm bütünlüğünü onaylar.",
    import_req_label: "İstek JSON (AskRequestV2)",
    import_rep_label: "Rapor JSON (AnswerReportV2)",
    import_btn: "Raporu yeniden doğrula",
    import_reading: "Dosya okunuyor… Lütfen okuma tamamlanınca tekrar deneyin.",
    quote_summary: "Bir alıntıyı doğrula (Kuran / Hadis / Mevzûât)",
    quote_label: "Arapça metin ve varsa kaynak numarası",
    quote_btn: "Alıntıyı kontrol et",
    footer_text: "Soru ve alıntılar cihazında çevrimdışı işlenir. Takhrij dil modeli kullanmaz.",
    modes: {
      grounded_answer: "Kaynaklı açıklama",
      reference: "Kaynak metni",
      passage_search: "Metin araması · Dinî hüküm verilmedi",
      abstained: "Yanıt verilmedi (çekilme)",
    },
    verify_btn: "Raporu doğrula",
    export_req: "İsteği dışa aktar (JSON)",
    export_rep: "Raporu dışa aktar (JSON)",
    verify_ok: "Bu rapor aynı sürümde yeniden üretildi. Bu kontrol dinî yorumu değil tekrar üretilebilirliği doğrular.",
    verify_fail: (code) => `Rapor yeniden doğrulanamadı (kod: ${code}).`,
    verify_err: "Rapor veya istek JSON biçimi geçersiz.",
    tr_label: { tr: "Türkçe meal", en: "İngilizce meal (Pickthall)" },
    placeholder: "Bakara 2:183 veya “Dinde zorlama yoktur” hangi ayette geçiyor?",
    placeholder_follow: "Bu konuda devam sorusu yaz…",
    cap_title: "Etkin çevrimdışı yetenekler (V2 üretim paketi):",
    cap_ref: "Numaralı kayıt ve aralık (TR / EN / AR): Etkin (örn. Bakara 2:183, Tâhâ 20:25–28, Müslim 2699.01)",
    cap_search: "Tam alıntı ve metin araması (TR / EN / AR): Etkin",
    cap_explain: (counts) => `V2 kaynaklı açıklamalar: TR=${counts.tr}, EN=${counts.en}, AR=${counts.ar} onaylı kayıt (insan/uzman incelemesi bekleyen konular review_pending ile çekilir).`,
    examples: [
      { q: "Bakara 2:183", inLoc: "tr", outLoc: "tr" },
      { q: "Tâhâ 20:25-28", inLoc: "tr", outLoc: "tr" },
      { q: "Müslim 2699.01", inLoc: "tr", outLoc: "tr" },
      { q: "“Dinde zorlama yoktur” hangi ayette geçiyor?", inLoc: "tr", outLoc: "tr" },
      { q: "Müslim 2699", inLoc: "tr", outLoc: "tr" },
    ],
    verdicts: {
      verified: "Alıntı ve varsa kaynak bilgisi eşleşti.",
      partially_verified: "Kısmen doğrulandı.",
      flagged: "Metinde veya kaynakta uyuşmazlık var.",
      caution: "İnceleme gerekiyor.",
      suggested_match: "Yalnızca okunuş benzerliği bulundu.",
      personal_or_unattributed: "Doğrulanmış bir alıntı bulunamadı.",
    },
    check_text_label: "Metin doğrulaması",
    check_ref_label: "Kaynak doğrulaması",
    check_states: {
      matched: "Eşleşti",
      mismatch: "Uyuşmazlık",
      caution: "Uyarı / kontrol gerekli",
      none: "Alıntı / atıf bulunamadı",
    },
  },
  en: {
    dir: "ltr",
    title: "Takhrij · Verified Evidence Explorer (TR / EN / AR)",
    nav_verify: "Verify Quote",
    hero_a: "Ask clearly,",
    hero_b: "read the source.",
    scope: "Look up Quran verses or hadith numbers, run exact-quote search, or ask questions in Turkish, English, or Arabic. Every report can be verified offline against its pinned bundle.",
    input_label: "Enter your question or source reference",
    new_chat: "+ New chat",
    in_locale_label: "Question language",
    out_locale_label: "Answer language",
    engine_mode_label: "Engine mode",
    mode_v2: "V2 · Trilingual production bundle (TR / EN / AR)",
    mode_v1: "Legacy Turkish v1 · 98 topics (unreviewed catalog)",
    legacy_badge: "Legacy Turkish v1 (unreviewed catalog, opt-in only)",
    topic_prefix: "Topic",
    send: "Send",
    loading: "Loading offline corpus…",
    limitations: "Takhrij never issues personal fatwas, uses zero LLMs, and runs 100% locally in your browser. Questions are never persisted or placed in the URL. Exported JSON files may contain sensitive personal text.",
    import_summary: "Verify a saved V2 report offline (JSON)",
    import_note: "Select separate request and report JSON files or paste raw JSON. Raw JSON is checked for duplicate keys in Rust before parsing. `verified` confirms deterministic replay and record/span integrity only—never independent semantic truth or scholarly approval.",
    import_req_label: "Request JSON (AskRequestV2)",
    import_rep_label: "Report JSON (AnswerReportV2)",
    import_btn: "Verify report",
    import_reading: "Reading file… Please wait until loading finishes.",
    quote_summary: "Verify a quotation (Quran / Hadith / Mawdu'at)",
    quote_label: "Arabic text and optional citation",
    quote_btn: "Verify quote",
    footer_text: "All queries run offline on your device with zero AI models.",
    modes: {
      grounded_answer: "Grounded explanation",
      reference: "Primary source record",
      passage_search: "Text search · No doctrinal ruling issued",
      abstained: "Abstained",
    },
    verify_btn: "Verify report",
    export_req: "Export Request JSON",
    export_rep: "Export Report JSON",
    verify_ok: "This report was reproduced identically in the same engine and bundle version. This verifies reproducibility, not scholarly interpretation.",
    verify_fail: (code) => `Report did not verify (code: ${code}).`,
    verify_err: "Invalid request or report JSON.",
    tr_label: { tr: "Turkish translation (Yazır)", en: "English translation (Pickthall)" },
    placeholder: "Al-Baqarah 2:183 or Which verse contains “There is no compulsion in religion”?",
    placeholder_follow: "Ask a follow-up on this topic…",
    cap_title: "Active offline capabilities (V2 production bundle):",
    cap_ref: "Exact reference & range lookup (TR / EN / AR): Active (e.g. Al-Baqarah 2:183, Ta-Ha 20:25–28, Sahih Muslim 2699.01)",
    cap_search: "Exact-quote & passage search (TR / EN / AR): Active",
    cap_explain: (counts) => `V2 grounded explanations: TR=${counts.tr}, EN=${counts.en}, AR=${counts.ar} approved claims (unreviewed topics abstain with review_pending).`,
    examples: [
      { q: "Al-Baqarah 2:183", inLoc: "en", outLoc: "en" },
      { q: "Ta-Ha 20:25–28", inLoc: "en", outLoc: "en" },
      { q: "Sahih Muslim 2699.01", inLoc: "en", outLoc: "en" },
      { q: "Which verse contains “There is no compulsion in religion”?", inLoc: "en", outLoc: "en" },
      { q: "Sahih Muslim 2699", inLoc: "en", outLoc: "en" },
    ],
    verdicts: {
      verified: "Quotation and citation verified.",
      partially_verified: "Partially verified.",
      flagged: "Text or citation mismatch flagged.",
      caution: "Review needed.",
      suggested_match: "Phonetic match only.",
      personal_or_unattributed: "No verified quotation detected.",
    },
    check_text_label: "Text verification",
    check_ref_label: "Citation verification",
    check_states: {
      matched: "Verified",
      mismatch: "Mismatch",
      caution: "Warning / review needed",
      none: "Not present / unverified",
    },
  },
  ar: {
    dir: "rtl",
    title: "تخريج · مستكشف النصوص الموثقة (عربي / تركي / إنجليزي)",
    nav_verify: "تحقق من اقتباس",
    hero_a: "اطرح سؤالك،",
    hero_b: "واقرأ النص الأصلي.",
    scope: "ابحث برقم الآية أو الحديث أو بالاقتباس الحرفي أو اطرح سؤالًا بالعربية أو التركية أو الإنجليزية. يمكن إعادة التحقق من كل تقرير دون إنترنت.",
    input_label: "اكتب سؤالك أو رقم المصدر",
    new_chat: "+ محادثة جديدة",
    in_locale_label: "لغة السؤال",
    out_locale_label: "لغة الإجابة",
    engine_mode_label: "وضع المحرك",
    mode_v2: "V2 · الحزمة الإنتاجية ثلاثية اللغات (AR / EN / TR)",
    mode_v1: "التركي القديم v1 · 98 موضوعًا (غير مراجَع خارجيًا)",
    legacy_badge: "الوضع التركي القديم v1 (اختيار صريح، غير مراجَع خارجيًا)",
    topic_prefix: "الموضوع",
    send: "إرسال",
    loading: "جارٍ تحميل المصادر المحلية…",
    limitations: "لا يصدر تخريج فتاوى شخصية ولا يستخدم نماذج لغوية، ويعمل كاملًا على جهازك دون اتصال. لا تُحفظ الأسئلة ولا تُكتب في الرابط. تذكّر أن الملفات المصدّرة قد تحتوي على معلومات شخصية.",
    import_summary: "التحقق من تقرير V2 محفوظ دون إنترنت (JSON)",
    import_note: "اختر ملفي الطلب والتقرير بشكل منفصل أو الصق النص الخام. يُفحص النص الخام في نواة Rust لرفض المفاتيح المكررة قبل التحليل. يؤكد التحقق (`verified`) إعادة الإنتاج الحتمية وسلامة السجل والنص فقط، لا الصواب الدلالي أو الاعتماد العلمي.",
    import_req_label: "ملف الطلب (AskRequestV2)",
    import_rep_label: "ملف التقرير (AnswerReportV2)",
    import_btn: "إعادة التحقق من التقرير",
    import_reading: "جارٍ قراءة الملف… يُرجى الانتظار حتى تكتمل القراءة.",
    quote_summary: "تحقق من اقتباس (قرآن / حديث / موضوعات)",
    quote_label: "النص العربي والمرجع إن وُجد",
    quote_btn: "فحص الاقتباس",
    footer_text: "تُعالج الأسئلة والاقتباسات محليًا دون اتصال ودون نماذج ذكاء اصطناعي.",
    modes: {
      grounded_answer: "شرح موثّق بالدليل",
      reference: "النص الأصلي للمرجع",
      passage_search: "بحث نصي · لا يُعدّ حكمًا شرعيًا",
      abstained: "امتناع عن الإجابة",
    },
    verify_btn: "تحقق من التقرير",
    export_req: "تصدير الطلب (JSON)",
    export_rep: "تصدير التقرير (JSON)",
    verify_ok: "أُعيد إنتاج هذا التقرير بدقة في الإصدار نفسه. يثبت هذا التكرار الحتمي وليس التفسير الشرعي.",
    verify_fail: (code) => `تعذّر إعادة التحقق من التقرير (الرمز: ${code}).`,
    verify_err: "صيغة ملف الطلب أو التقرير غير صالحة.",
    tr_label: { tr: "الترجمة التركية (يازير)", en: "الترجمة الإنجليزية (بيكثال)" },
    placeholder: "البقرة ٢:١٨٣ أو في أي آية ورد «لَآ إِكْرَاهَ فِى ٱلدِّينِ»؟",
    placeholder_follow: "اكتب سؤالًا تكميليًا حول هذا الموضوع…",
    cap_title: "القدرات النشطة دون اتصال (حزمة الإنتاج V2):",
    cap_ref: "استرجاع الآيات والنطاقات والأحاديث بالرقم (AR / EN / TR): نشط (مثل البقرة ٢:١٨٣، طه ٢٠:٢٥–٢٨، صحيح مسلم ٢٦٩٩.٠١)",
    cap_search: "البحث بالاقتباس الحرفي والنصي (AR / EN / TR): نشط",
    cap_explain: (counts) => `الشروحات الموثّقة V2: AR=${counts.ar}، EN=${counts.en}، TR=${counts.tr} (الموضوعات بانتظار المراجعة العلمية واللغوية تمتنع برمز review_pending).`,
    examples: [
      { q: "البقرة ٢:١٨٣", inLoc: "ar", outLoc: "ar" },
      { q: "طه ٢٠:٢٥–٢٨", inLoc: "ar", outLoc: "ar" },
      { q: "صحيح مسلم ٢٦٩٩.٠١", inLoc: "ar", outLoc: "ar" },
      { q: "في أي آية ورد «لَآ إِكْرَاهَ فِى ٱلدِّينِ»؟", inLoc: "ar", outLoc: "ar" },
      { q: "صحيح مسلم ٢٦٩٩", inLoc: "ar", outLoc: "ar" },
    ],
    verdicts: {
      verified: "تم التحقق من النص والمرجع.",
      partially_verified: "تحقق جزئي.",
      flagged: "يوجد تعارض في النص أو المرجع.",
      caution: "يتطلب مراجعة.",
      suggested_match: "تشابه لفظي فقط.",
      personal_or_unattributed: "لم يُعثر على اقتباس موثّق.",
    },
    check_text_label: "التحقق من النص",
    check_ref_label: "التحقق من المرجع",
    check_states: {
      matched: "متطابق",
      mismatch: "تعارض",
      caution: "تنبيه / يتطلب مراجعة",
      none: "غير موجود / غير مؤكد",
    },
  },
};

function el(tag, text, className) {
  const node = document.createElement(tag);
  if (text !== null && text !== undefined && text !== "") node.textContent = text;
  if (className) node.className = className;
  return node;
}

/**
 * Safely wraps numeric reference tokens (e.g. 2699.01, 20:25–28, quran:2:183)
 * inside <bdi dir="ltr"> so RTL Arabic paragraphs preserve visual and copy order.
 */
function appendBidiSafeText(container, text) {
  const re = /([a-z0-9-]+:(?:arabic|seq):[0-9]+(?:\.[0-9]+)?|quran:[0-9]+:[0-9]+|[0-9]+[:\/][0-9]+(?:[-–][0-9]+)?|[0-9]+\.[0-9]+|#[0-9]+(?:\.[0-9]+)?)/g;
  let last = 0;
  let m;
  while ((m = re.exec(text)) !== null) {
    if (m.index > last) {
      container.append(document.createTextNode(text.slice(last, m.index)));
    }
    const bdi = document.createElement("bdi");
    bdi.dir = "ltr";
    bdi.textContent = m[0];
    container.append(bdi);
    last = m.index + m[0].length;
  }
  if (last < text.length) {
    container.append(document.createTextNode(text.slice(last)));
  }
}

/**
 * UTF-8 byte-offset highlighting (`04 §5.6`): encodes with TextEncoder, slices
 * byte ranges, decodes each slice strictly via TextDecoder, and mounts strictly
 * with textContent / TextNodes (NEVER innerHTML, NEVER UTF-16 .slice on byte indices!).
 */
function highlightUtf8Bytes(node, text, byteRanges) {
  node.replaceChildren();
  if (!byteRanges || !byteRanges.length) {
    node.textContent = text;
    return;
  }
  const bytes = encoder.encode(text);
  const sorted = [...byteRanges]
    .filter(([s, e]) => Number.isInteger(s) && Number.isInteger(e) && s >= 0 && s < e && e <= bytes.length)
    .sort((a, b) => a[0] - b[0]);
  if (!sorted.length) {
    node.textContent = text;
    return;
  }
  let cursor = 0;
  for (const [start, end] of sorted) {
    if (end <= cursor) continue;
    const s = Math.max(start, cursor);
    if (s > cursor) {
      node.append(document.createTextNode(decoder.decode(bytes.subarray(cursor, s))));
    }
    const mark = document.createElement("mark");
    mark.textContent = decoder.decode(bytes.subarray(s, end));
    node.append(mark);
    cursor = end;
  }
  if (cursor < bytes.length) {
    node.append(document.createTextNode(decoder.decode(bytes.subarray(cursor))));
  }
}

function downloadJson(filename, obj) {
  const blob = new Blob([JSON.stringify(obj, null, 2) + "\n"], { type: "application/json;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function renderCapabilities() {
  if (!bundleInfo) return;
  const t = I18N[uiLocale];
  capEl.replaceChildren();
  capEl.append(el("strong", t.cap_title));
  const ul = document.createElement("ul");
  for (const line of [t.cap_ref, t.cap_search, t.cap_explain(bundleInfo.active_claim_counts)]) {
    const li = document.createElement("li");
    appendBidiSafeText(li, line);
    ul.append(li);
  }
  capEl.append(ul);
  const meta = byId("bundle-meta");
  meta.replaceChildren();
  meta.append(document.createTextNode(" · "));
  const bdi = document.createElement("bdi");
  bdi.dir = "ltr";
  bdi.textContent = `v2 rules=${bundleInfo.rules_version} bundle=${bundleInfo.bundle_sha256.slice(0, 12)}`;
  meta.append(bdi);
}

function renderExamples() {
  const t = I18N[uiLocale];
  examplesEl.replaceChildren();
  for (const ex of t.examples) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.dir = ex.inLoc === "ar" ? "rtl" : "ltr";
    appendBidiSafeText(btn, ex.q);
    btn.dataset.q = ex.q;
    btn.dataset.inLoc = ex.inLoc;
    btn.dataset.outLoc = ex.outLoc;
    examplesEl.append(btn);
  }
}

function applyUiLocale(locale) {
  uiLocale = locale;
  const t = I18N[locale];
  document.documentElement.lang = locale;
  document.documentElement.dir = t.dir;
  document.title = t.title;
  for (const btn of document.querySelectorAll("[data-ui-lang]")) {
    btn.setAttribute("aria-pressed", String(btn.dataset.uiLang === locale));
  }
  for (const node of document.querySelectorAll("[data-i18n]")) {
    const key = node.dataset.i18n;
    if (node === statusEl && wasmApi) {
      continue;
    }
    if (typeof t[key] === "string") {
      node.textContent = t[key];
    }
  }
  if (
    wasmApi &&
    (statusEl.textContent === I18N.tr.loading ||
      statusEl.textContent === I18N.en.loading ||
      statusEl.textContent === I18N.ar.loading)
  ) {
    statusEl.textContent = "";
  }
  input.placeholder = previousTopic ? t.placeholder_follow : t.placeholder;
  renderCapabilities();
  renderExamples();
}

function setTopic(tid, label) {
  previousTopic = tid || null;
  previousTopicLabel = label || null;
  topicBtn.hidden = !previousTopic;
  byId("subject").textContent = previousTopicLabel || previousTopic || "";
  input.placeholder = previousTopic ? I18N[uiLocale].placeholder_follow : I18N[uiLocale].placeholder;
  suggestionsEl.replaceChildren();
}

function renderPassageCard(item, index, byteRanges, cardId, open, turnLocale) {
  const t = I18N[turnLocale] || I18N[uiLocale];
  const card = el("details", null, "passage");
  card.id = cardId;
  card.open = open;

  const summary = document.createElement("summary");
  appendBidiSafeText(summary, `[${index + 1}] ${item.reference} (${item.source_id})`);

  const arabic = el("blockquote", null);
  arabic.lang = "ar";
  arabic.dir = "rtl";
  highlightUtf8Bytes(arabic, item.arabic, byteRanges);

  card.append(summary, arabic);

  if (item.translation) {
    const label = t.tr_label[item.translation.locale] || item.translation.edition_id;
    card.append(el("h3", label));
    const p = el("p", item.translation.text);
    p.lang = item.translation.locale;
    p.dir = "ltr";
    card.append(p);
  }

  const meta = el("small", null);
  appendBidiSafeText(
    meta,
    item.translation
      ? `${item.edition_id} · ${item.translation.edition_id}`
      : item.edition_id
  );
  card.append(meta);
  return card;
}

function renderTurn(frozenReq, frozenRep) {
  const turnLocale = frozenRep.output_locale;
  const t = I18N[turnLocale] || I18N[uiLocale];
  const turn = el("article", null, "turn");
  turn.dataset.mode = frozenRep.mode;
  turn.lang = turnLocale;
  turn.dir = t.dir;

  const msg = el("p", null, "message");
  msg.dir = "auto";
  appendBidiSafeText(msg, frozenReq.question);

  const metaLine = el("div", null, "turn-meta");
  appendBidiSafeText(
    metaLine,
    `${frozenReq.input_locale} → ${frozenReq.output_locale}` +
      (frozenReq.previous_topic ? ` · prev=${frozenReq.previous_topic}` : "") +
      ` · req=${frozenRep.request_sha256.slice(0, 10)}`
  );

  const heading = el("h2", t.modes[frozenRep.mode] || frozenRep.mode);
  heading.tabIndex = -1;
  turn.append(msg, metaLine, heading);

  const body = el("div", null, "answer");
  const turnIdx = turnsEl.childElementCount + 1;
  body.id = `answer-${turnIdx}`;
  heading.setAttribute("aria-describedby", body.id);

  const cards = frozenRep.evidence.map((item, idx) => {
    const ranges = frozenRep.claims
      .filter((c) => c.evidence_index === idx)
      .map((c) => [c.anchor.start_byte, c.anchor.end_byte]);
    const shouldOpen =
      frozenRep.mode === "reference" || (frozenRep.mode === "passage_search" && idx === 0);
    return renderPassageCard(item, idx, ranges, `${body.id}-src-${idx}`, shouldOpen, turnLocale);
  });

  if (frozenRep.claims.length) {
    for (const claim of frozenRep.claims) {
      const idx = claim.evidence_index;
      const p = el("p", claim.text);
      const link = el("a", `[${idx + 1}]`, "citation");
      link.href = `#${cards[idx].id}`;
      link.addEventListener("click", (ev) => {
        ev.preventDefault();
        cards[idx].open = true;
        const bq = cards[idx].querySelector("blockquote");
        highlightUtf8Bytes(bq, frozenRep.evidence[idx].arabic, [
          [claim.anchor.start_byte, claim.anchor.end_byte],
        ]);
        cards[idx].querySelector("summary").focus({ preventScroll: true });
        (cards[idx].querySelector("mark") || cards[idx]).scrollIntoView?.({ block: "center" });
      });
      p.append(document.createTextNode(" "), link);
      body.append(p);
    }
  } else {
    appendBidiSafeText(body, frozenRep.answer);
    if (frozenRep.reason) {
      const rBadge = el("small", null);
      appendBidiSafeText(rBadge, `reason=${frozenRep.reason}`);
      body.append(rBadge);
    }
  }

  turn.append(body, ...cards);

  // Per-turn verification + explicit separate Request/Report JSON exports using frozen snapshots
  const actions = el("div", null, "turn-actions");
  const vStatus = el("span", "", "verify-status");
  vStatus.setAttribute("role", "status");

  if (frozenRep.status === "answered") {
    const vBtn = el("button", t.verify_btn);
    vBtn.type = "button";
    vBtn.addEventListener("click", () => {
      try {
        const res = wasmApi.verify_answer_v2(frozenReq, frozenRep);
        vStatus.textContent = res.verified ? t.verify_ok : t.verify_fail(res.code);
      } catch {
        vStatus.textContent = t.verify_err;
      }
    });
    actions.append(vBtn);
  }

  const expReqBtn = el("button", t.export_req);
  expReqBtn.type = "button";
  expReqBtn.addEventListener("click", () =>
    downloadJson(`takhrij-request-${turnIdx}.json`, frozenReq)
  );
  const expRepBtn = el("button", t.export_rep);
  expRepBtn.type = "button";
  expRepBtn.addEventListener("click", () =>
    downloadJson(`takhrij-report-${turnIdx}.json`, frozenRep)
  );
  actions.append(expReqBtn, expRepBtn, vStatus);
  turn.append(actions);

  turnsEl.append(turn);

  // Only a single-topic grounded_answer establishes previous_topic for the next turn (`04 §5.4`)
  if (frozenRep.mode === "grounded_answer" && frozenRep.topic_id) {
    setTopic(frozenRep.topic_id, frozenRep.topic_label);
  } else {
    setTopic(null, null);
  }

  // Suggestions start an explicit new request when clicked, preserving their own text locale
  suggestionsEl.replaceChildren();
  for (const s of frozenRep.suggestions || []) {
    const sb = document.createElement("button");
    sb.type = "button";
    appendBidiSafeText(sb, s);
    sb.dataset.q = s;
    sb.dataset.inLoc = frozenRep.output_locale;
    suggestionsEl.append(sb);
  }

  byId("new").hidden = false;
  examplesEl.hidden = true;
  input.value = "";
  heading.focus({ preventScroll: true });
}

const AR_DIAG_TITLES = {
  "QUR-EXACT": "مطابقة حرفية للنص القرآني (تنزيل العثماني)",
  "QUR-CORRUPT": "تصحيف أو تحريف في نص الآية القرآنية",
  "QUR-SPLICED": "دمج آيات غير متتالية في اقتباس واحد",
  "QUR-INVALID-REF": "رقم سورة أو آية خارج النطاق أو غير صالح",
  "QUR-REF-MISMATCH": "تعارض بين رقم السورة/الآية والنص المقتبس",
  "QUR-HARAKAT-DIFF": "اختلاف في التشكيل عن نص تنزيل العثماني",
  "DUA-VERIFIED": "مطابقة حرفية لدعاء مأثور",
  "DUA-CORRUPT": "اختلاف لفظي في نص الدعاء المأثور",
  "HAD-VERIFIED": "مطابقة حرفية لمتن حديث عربي مضمّن",
  "HAD-CORRUPT": "اختلاف لفظي عن متن الحديث العربي المضمّن",
  "HAD-FAKE-REF": "رقم الحديث خارج حدود الكتاب المعتمد",
  "HAD-EDITION-WARN": "رقم الحديث يطابق الترقيم التسلسلي لطبعة بديلة",
  "HAD-REF-VALID": "رقم الحديث ضمن حدود الكتاب المعتمدة",
  "HAD-REF-MISMATCH": "تعارض بين رقم الحديث المذكور والمتن المقتبس",
  "HAD-REF-UNVERIFIED": "متن الكتاب المُحال إليه غير مضمّن للمقارنة النصية",
  "CONTEXT-OMITTED": "اقتطاع نفي أو قيد سابق يُغيّر المعنى",
  "PHONETIC-MATCH": "تشابه لفظي صوتي فقط (لا يُعدّ توثيقًا حرفيًا)",
  "MWD-FABRICATED": "رواية أو دعاء موضوع معروف في قاعدة الموضوعات",
  "MWD-BASELESS": "عبارة لا أصل لها في كتب الحديث المعتمدة",
  "MWD-CHAIN-HOAX": "رسالة متداولة غير صحيحة النسبة",
  "MWD-MISATTRIBUTED": "نسبة غير صحيحة لمصدر شرعي",
  "MWD-WEAK-ALT": "صيغة ضعيفة مع وجود بديل ثابت",
  "MWD-MENTION": "ذكر لرواية موضوعة في سياق الرد أو التنبيه",
  "DUA-PERSONAL": "دعاء شخصي غير منسوب لنص محدد",
};

function renderLegacyTurn(rawQuestion, prevTopicUsed, rep) {
  const t = I18N[uiLocale];
  const turn = el("article", null, "turn");
  turn.dataset.mode = rep.mode;
  turn.lang = "tr";
  turn.dir = "ltr";

  const msg = el("p", null, "message");
  msg.dir = "auto";
  appendBidiSafeText(msg, rawQuestion);

  const metaLine = el("div", null, "turn-meta");
  appendBidiSafeText(
    metaLine,
    `${t.legacy_badge}${prevTopicUsed ? ` · prev=${prevTopicUsed}` : ""}`
  );

  const heading = el("h2", t.modes[rep.mode] || rep.mode);
  heading.tabIndex = -1;
  turn.append(msg, metaLine, heading);

  const body = el("div", null, "answer");
  const turnIdx = turnsEl.childElementCount + 1;
  body.id = `answer-${turnIdx}`;
  heading.setAttribute("aria-describedby", body.id);
  appendBidiSafeText(body, rep.answer_tr || "");
  if (rep.reason) {
    const rBadge = el("small", null);
    appendBidiSafeText(rBadge, `reason=${rep.reason}`);
    body.append(rBadge);
  }

  const cards = (rep.evidence || []).map((item, idx) => {
    const card = el("details", null, "passage");
    card.id = `${body.id}-src-${idx}`;
    card.open = rep.mode === "reference" || idx === 0;
    const summary = document.createElement("summary");
    appendBidiSafeText(summary, `[${idx + 1}] ${item.reference}`);
    const arabic = el("blockquote", item.arabic || "");
    arabic.lang = "ar";
    arabic.dir = "rtl";
    card.append(summary, arabic);
    if (item.translation_tr) {
      card.append(el("h3", I18N.tr.tr_label.tr));
      card.append(el("p", item.translation_tr));
    }
    return card;
  });

  turn.append(body, ...cards);

  const actions = el("div", null, "turn-actions");
  const vStatus = el("span", "", "verify-status");
  vStatus.setAttribute("role", "status");
  if (rep.status === "answered" && wasmApi.verify_answer) {
    const vBtn = el("button", t.verify_btn);
    vBtn.type = "button";
    vBtn.addEventListener("click", () => {
      try {
        const ok = wasmApi.verify_answer(rawQuestion, rep, prevTopicUsed || undefined);
        vStatus.textContent = ok ? t.verify_ok : t.verify_fail("mismatch");
      } catch {
        vStatus.textContent = t.verify_err;
      }
    });
    actions.append(vBtn, vStatus);
  }
  turn.append(actions);
  turnsEl.append(turn);

  if (rep.mode === "grounded_answer" && rep.topic_id) {
    setTopic(rep.topic_id, rep.topic_tr || rep.topic_id);
  } else {
    setTopic(null, null);
  }

  suggestionsEl.replaceChildren();
  for (const s of rep.suggestions || []) {
    if (s.trim() === rawQuestion.trim()) continue;
    const sb = document.createElement("button");
    sb.type = "button";
    appendBidiSafeText(sb, s);
    sb.dataset.q = s;
    sb.dataset.inLoc = "tr";
    suggestionsEl.append(sb);
  }

  byId("new").hidden = false;
  examplesEl.hidden = true;
  input.value = "";
  heading.focus({ preventScroll: true });
}

function submitQuestion(questionText, overrideInLoc, overrideOutLoc) {
  if (busy || !wasmApi) return;
  // Preserve exact raw bytes of questionText before hashing/length checks (`P1-3`): never silently trim!
  if (!questionText || !questionText.trim()) return;
  busy = true;
  byId("submit-btn").disabled = true;
  try {
    const mode = engineModeSelect ? engineModeSelect.value : "v2";
    if (mode === "v1-tr") {
      const prev = previousTopic;
      const rep = Object.freeze(
        prev ? wasmApi.ask_followup(questionText, prev) : wasmApi.ask_question(questionText)
      );
      renderLegacyTurn(questionText, prev, rep);
      statusEl.textContent = "";
      return;
    }
    const req = Object.freeze({
      schema_version: 2,
      question: questionText,
      input_locale: overrideInLoc || inLocaleSelect.value,
      output_locale: overrideOutLoc || outLocaleSelect.value,
      previous_topic: previousTopic,
    });
    const rep = Object.freeze(wasmApi.ask_v2(req));
    renderTurn(req, rep);
    statusEl.textContent = "";
  } catch (err) {
    setTopic(null, null);
    statusEl.textContent = String(err || "Request error");
  } finally {
    busy = false;
    byId("submit-btn").disabled = false;
  }
}

function setupImportVerify() {
  const reqFile = byId("import-req-file");
  const repFile = byId("import-rep-file");
  const reqTxt = byId("import-req-text");
  const repTxt = byId("import-rep-text");
  const resEl = byId("import-result");
  const importForm = byId("import-form");
  const submitBtn = importForm.querySelector("button");

  let reqReadGen = 0;
  let repReadGen = 0;
  let reqReading = false;
  let repReading = false;

  const syncImportSubmitState = () => {
    if (submitBtn) submitBtn.disabled = reqReading || repReading;
  };
  const invalidateImportResult = () => {
    resEl.replaceChildren();
  };

  // Clear stale verification status immediately on ANY text edit or paste, and cancel in-flight file reads
  for (const evName of ["input", "change"]) {
    reqTxt.addEventListener(evName, () => {
      reqReadGen += 1;
      reqReading = false;
      syncImportSubmitState();
      invalidateImportResult();
    });
    repTxt.addEventListener(evName, () => {
      repReadGen += 1;
      repReading = false;
      syncImportSubmitState();
      invalidateImportResult();
    });
  }

  reqFile.addEventListener("change", async () => {
    invalidateImportResult();
    const myGen = ++reqReadGen;
    const file = reqFile.files?.[0];
    if (!file) {
      reqReading = false;
      syncImportSubmitState();
      return;
    }
    reqReading = true;
    syncImportSubmitState();
    try {
      const txt = await file.text();
      if (myGen === reqReadGen) {
        reqTxt.value = txt;
        invalidateImportResult();
      }
    } catch {
      if (myGen === reqReadGen) {
        reqTxt.value = "";
        invalidateImportResult();
      }
    } finally {
      if (myGen === reqReadGen) {
        reqReading = false;
        syncImportSubmitState();
      }
    }
  });

  repFile.addEventListener("change", async () => {
    invalidateImportResult();
    const myGen = ++repReadGen;
    const file = repFile.files?.[0];
    if (!file) {
      repReading = false;
      syncImportSubmitState();
      return;
    }
    repReading = true;
    syncImportSubmitState();
    try {
      const txt = await file.text();
      if (myGen === repReadGen) {
        repTxt.value = txt;
        invalidateImportResult();
      }
    } catch {
      if (myGen === repReadGen) {
        repTxt.value = "";
        invalidateImportResult();
      }
    } finally {
      if (myGen === repReadGen) {
        repReading = false;
        syncImportSubmitState();
      }
    }
  });

  importForm.addEventListener("submit", (ev) => {
    ev.preventDefault();
    invalidateImportResult();
    const t = I18N[uiLocale];
    if (reqReading || repReading) {
      resEl.textContent = t.import_reading;
      return;
    }
    try {
      const res = wasmApi.verify_answer_v2_json(reqTxt.value, repTxt.value);
      resEl.textContent = res.verified ? t.verify_ok : t.verify_fail(res.code);
    } catch (err) {
      resEl.textContent = `${t.verify_err} (${err})`;
    }
  });
}

function setupQuoteCheck() {
  const checkForm = byId("check-form");
  const quote = byId("quote");
  const verdict = byId("verdict");
  quote.addEventListener("input", () => verdict.replaceChildren());
  checkForm.addEventListener("submit", (ev) => {
    ev.preventDefault();
    verdict.replaceChildren();
    const t = I18N[uiLocale];
    try {
      const rep = wasmApi.verify_text(quote.value);
      verdict.append(el("h3", t.verdicts[rep.verdict] || rep.verdict));
      const codes = rep.diagnostics.map((d) => d.code);
      const textMatched = codes.some((c) => c === "QUR-EXACT" || c === "HAD-VERIFIED" || c === "DUA-VERIFIED");
      const textFlagged = codes.some((c) =>
        c === "QUR-CORRUPT" || c === "QUR-SPLICED" || c === "HAD-CORRUPT" || c === "DUA-CORRUPT" || c === "MAWDU-MATCH"
      );
      const textCaution = codes.some((c) => c === "CONTEXT-OMITTED" || c === "QUR-HARAKAT-DIFF" || c === "PHONETIC-MATCH");
      const refMismatch = codes.some((c) =>
        c === "HAD-REF-MISMATCH" || c === "QUR-REF-MISMATCH" || c === "HAD-FAKE-REF" || c === "QUR-INVALID-REF"
      );
      const refCaution = codes.some((c) => c === "HAD-EDITION-WARN" || c === "HAD-REF-UNVERIFIED");
      const textState = textFlagged
        ? t.check_states.mismatch
        : textCaution
        ? t.check_states.caution
        : textMatched
        ? t.check_states.matched
        : t.check_states.none;
      const refState = refMismatch
        ? t.check_states.mismatch
        : refCaution
        ? t.check_states.caution
        : textMatched && rep.verdict === "verified"
        ? t.check_states.matched
        : t.check_states.none;
      verdict.append(
        el(
          "p",
          `${t.check_text_label}: ${textState} · ${t.check_ref_label}: ${refState}`,
          "check-breakdown"
        )
      );
      for (const item of rep.diagnostics) {
        // Real WASM Diagnostic uses `title` (EN) and `title_tr` (TR); localize Arabic cleanly (`P1-3`)
        const title =
          uiLocale === "tr"
            ? item.title_tr || item.title
            : uiLocale === "ar"
            ? AR_DIAG_TITLES[item.code] || item.title
            : item.title;
        const msg =
          uiLocale === "tr"
            ? item.message_tr || item.message_en
            : item.message_en;
        const p = el("p", null);
        appendBidiSafeText(p, `[${item.code}] ${title}`);
        const sm = el("small", null);
        appendBidiSafeText(sm, msg);
        verdict.append(p, sm);
      }
    } catch {
      verdict.textContent = t.verify_err;
    }
  });
  checkForm.querySelector("fieldset").disabled = false;
}

async function start() {
  const mod = await import("./pkg/takhrij_wasm.js");
  const { default: init } = mod;
  await init();
  if (!mod.ask_v2 || !mod.verify_answer_v2 || !mod.verify_answer_v2_json || !mod.v2_bundle_info || !mod.verify_text) {
    throw new Error("Missing V2 WASM exports");
  }
  wasmApi = mod;
  bundleInfo = mod.v2_bundle_info();

  function syncEngineLocaleControls(syncValues = false) {
    const legacy = Boolean(engineModeSelect && engineModeSelect.value === "v1-tr");
    inLocaleSelect.disabled = legacy;
    outLocaleSelect.disabled = legacy;
    if (legacy) {
      inLocaleSelect.value = "tr";
      outLocaleSelect.value = "tr";
    } else if (syncValues) {
      inLocaleSelect.value = uiLocale;
      outLocaleSelect.value = uiLocale;
    }
  }

  for (const btn of document.querySelectorAll("[data-ui-lang]")) {
    btn.addEventListener("click", () => {
      const loc = btn.dataset.uiLang;
      applyUiLocale(loc);
      syncEngineLocaleControls(true);
    });
  }

  if (engineModeSelect) {
    engineModeSelect.addEventListener("change", () => {
      setTopic(null, null);
      syncEngineLocaleControls(false);
    });
  }

  applyUiLocale("tr");
  syncEngineLocaleControls(true);
  setupImportVerify();
  setupQuoteCheck();

  examplesEl.addEventListener("click", (ev) => {
    const btn = ev.target.closest("button");
    if (!btn) return;
    setTopic(null, null);
    const legacy = Boolean(engineModeSelect && engineModeSelect.value === "v1-tr");
    if (!legacy) {
      if (btn.dataset.inLoc) inLocaleSelect.value = btn.dataset.inLoc;
      if (btn.dataset.outLoc) outLocaleSelect.value = btn.dataset.outLoc;
    }
    input.value = btn.dataset.q || btn.textContent;
    submitQuestion(input.value, legacy ? "tr" : btn.dataset.inLoc, legacy ? "tr" : btn.dataset.outLoc);
  });

  suggestionsEl.addEventListener("click", (ev) => {
    const btn = ev.target.closest("button");
    if (!btn) return;
    setTopic(null, null);
    const legacy = Boolean(engineModeSelect && engineModeSelect.value === "v1-tr");
    const suggInLoc = btn.dataset.inLoc || inLocaleSelect.value;
    if (!legacy && btn.dataset.inLoc) {
      inLocaleSelect.value = btn.dataset.inLoc;
    }
    input.value = btn.dataset.q || btn.textContent;
    submitQuestion(input.value, legacy ? "tr" : suggInLoc, legacy ? "tr" : outLocaleSelect.value);
  });

  topicBtn.addEventListener("click", () => {
    setTopic(null, null);
    input.focus();
  });

  byId("new").addEventListener("click", () => {
    setTopic(null, null);
    turnsEl.replaceChildren();
    form.reset();
    syncEngineLocaleControls(true);
    examplesEl.hidden = false;
    byId("new").hidden = true;
    statusEl.textContent = "";
    input.focus();
  });

  form.addEventListener("submit", (ev) => {
    ev.preventDefault();
    submitQuestion(input.value);
  });

  form.querySelector("fieldset").disabled = false;
  examplesEl.hidden = false;
  statusEl.textContent = "";
}

start().catch((err) => {
  statusEl.textContent = `Offline engine failed to load: ${err}`;
});
