const byId = id => document.getElementById(id);
const form = byId("ask-form");
const status = byId("status");
const input = byId("question");
const turns = byId("turns");
const examples = byId("examples");
const suggestions = byId("suggestions");
const topic = byId("topic");
let previousTopic = null;

function element(tag, text, className) {
  const el = document.createElement(tag);
  if (text) el.textContent = text;
  if (className) el.className = className;
  return el;
}

function addQuestions(container, questions) {
  container.replaceChildren();
  for (const question of questions) {
    const button = element("button", question);
    button.type = "button";
    container.append(button);
  }
}

// Mark only verbatim substrings. Keep the original full source text intact.
function highlight(node, anchors) {
  const text = node.textContent;
  const ranges = [];
  for (const anchor of anchors) {
    const start = text.indexOf(anchor);
    if (anchor && start >= 0) ranges.push([start, start + anchor.length]);
  }
  if (!ranges.length) return;
  ranges.sort((a, b) => a[0] - b[0]);
  node.replaceChildren();
  let cursor = 0;
  for (const [start, end] of ranges) {
    if (end <= cursor) continue;
    node.append(text.slice(cursor, start), element("mark", text.slice(Math.max(start, cursor), end)));
    cursor = end;
  }
  node.append(text.slice(cursor));
}

function passage(item, index, anchors, id, open) {
  const card = element("details", null, "passage");
  card.id = id;
  card.open = open;
  const summary = element("summary", "[" + (index + 1) + "] " + item.reference);
  const arabic = element("blockquote", item.arabic);
  arabic.lang = "ar";
  arabic.dir = "rtl";
  const meal = element("p", item.translation_tr);
  const sourceText = item.translation_tr ? meal : arabic;
  if (anchors.some(anchor => !anchor || !sourceText.textContent.includes(anchor))) {
    throw new Error("Evidence anchor not found");
  }
  highlight(sourceText, anchors);
  card.append(summary, arabic);
  if (item.translation_tr) {
    card.append(element("h3", "Türkçe meal"), meal);
  }
  card.append(element("small", item.source));
  return card;
}

function citation(card, claim, reference) {
  const index = claim.evidence_index;
  const link = element("a", "[" + (index + 1) + "]", "citation");
  link.href = "#" + card.id;
  link.setAttribute("aria-label", reference + " kaynağını göster");
  link.addEventListener("click", event => {
    event.preventDefault();
    card.open = true;
    // Several claims can share one verse, even with overlapping excerpts.
    highlight(card.querySelector("p") || card.querySelector("blockquote"), [claim.anchor]);
    card.querySelector("summary").focus({ preventScroll: true });
    (card.querySelector("mark") || card).scrollIntoView?.({ block: "center" });
  });
  return link;
}

function replayControl(verify, question, report, context) {
  const group = element("div", null, "replay");
  const button = element("button", "Kaynakları tekrar kontrol et");
  button.type = "button";
  const result = element("span");
  result.setAttribute("role", "status");
  button.addEventListener("click", () => {
    try {
      result.textContent = verify(question, report, context)
        ? "Yanıt ve kaynaklar yerel kayıtlarla eşleşti. Bu kontrol dinî yorumu değerlendirmez."
        : "Yanıt veya kaynaklar yerel kayıtlarla eşleşmedi.";
    } catch {
      result.textContent = "Kaynaklar tekrar kontrol edilemedi.";
    }
  });
  group.append(button, result);
  return group;
}

function render(question, report, verify) {
  const labels = {
    grounded_answer: "Kaynaklı açıklama",
    reference: "Kaynak metni",
    passage_search: "Metin araması · Dinî hüküm verilmedi",
    abstained: "Bu soruyu yanıtlayamadım",
  };
  const turn = element("article", null, "turn");
  const message = element("p", question, "message");
  message.dir = "auto";
  const heading = element("h2", labels[report.mode]);
  heading.tabIndex = -1;
  turn.dataset.mode = report.mode;
  turn.append(message, heading);

  const body = element("div", null, "answer");
  body.id = "answer-" + (turns.childElementCount + 1);
  heading.setAttribute("aria-describedby", body.id);
  const cards = report.evidence.map((item, index) => {
    const anchors = report.claims.filter(c => c.evidence_index === index).map(c => c.anchor);
    return passage(item, index, anchors, body.id + "-source-" + index,
      report.mode === "reference" || (report.mode === "passage_search" && index === 0));
  });
  for (const claim of report.claims) {
    const index = claim.evidence_index;
    const line = element("p", claim.text_tr);
    line.append(" ", citation(cards[index], claim, report.evidence[index].reference));
    body.append(line);
  }
  if (!report.claims.length) body.textContent = report.answer_tr;
  turn.append(body, ...cards);
  if (report.status === "answered") {
    turn.append(replayControl(verify, question, report, previousTopic));
  }
  turns.append(turn);

  setTopic(report.status === "abstained" ? null : report);
  addQuestions(suggestions, report.suggestions);
  byId("topics").open = false;
  byId("new").hidden = false;
  examples.hidden = true;
  input.value = "";
  heading.focus({ preventScroll: true });
  turn.scrollIntoView?.({ block: "start" });
}

function setTopic(report) {
  previousTopic = report?.topic_id || null;
  topic.hidden = !previousTopic;
  const name = report?.topic_tr || previousTopic || "";
  byId("subject").textContent = name;
  topic.setAttribute("aria-label", name + " konusunu bırak");
  input.placeholder = previousTopic ? "Bu konuda başka bir soru sor…" : "Bir soru veya kaynak yaz…";
  suggestions.replaceChildren();
}

function chooseExample(event) {
  const button = event.target.closest("button");
  if (!button) return;
  if (event.currentTarget !== suggestions) setTopic(null);
  input.value = button.textContent;
  form.requestSubmit();
}

function setupVerification(verify) {
  const checkForm = document.getElementById("check-form");
  const quote = document.getElementById("quote");
  const verdict = document.getElementById("verdict");
  const labels = {
    verified: "Alıntı ve varsa kaynak bilgisi eşleşti.",
    partially_verified: "Kısmen doğrulandı. Bir ifade veya kaynak atfı doğrulama dışında kaldı.",
    flagged: "Metinde veya kaynakta uyuşmazlık var.",
    caution: "İnceleme gerekiyor.",
    suggested_match: "Yalnızca okunuş benzerliği bulundu.",
    personal_or_unattributed: "Doğrulanmış bir alıntı bulunamadı.",
  };
  quote.addEventListener("input", () => verdict.replaceChildren());
  checkForm.addEventListener("submit", (event) => {
    event.preventDefault();
    verdict.replaceChildren();
    try {
      const report = verify(quote.value);
      verdict.append(element("h3", labels[report.verdict] || "Doğrulanamadı."));
      for (const item of report.diagnostics) {
        verdict.append(element("p", item.title_tr), element("small", item.message_tr));
      }
    } catch {
      verdict.textContent = "Metin kontrol edilemedi.";
    }
  });
  checkForm.querySelector("fieldset").disabled = false;
}

async function start() {
  const { default: init, ask_question, ask_followup, list_questions, verify_answer, verify_text } = await import("./pkg/takhrij_wasm.js");
  await init();
  if (!ask_question || !ask_followup || !list_questions || !verify_answer || !verify_text) throw new Error("Missing WASM exports");
  setupVerification(verify_text);
  const catalog = byId("catalog");
  addQuestions(catalog, list_questions());
  byId("topics").hidden = !catalog.childElementCount;
  for (const container of [examples, suggestions, catalog]) {
    container.addEventListener("click", chooseExample);
  }
  topic.addEventListener("click", () => {
    setTopic(null);
    input.focus();
  });
  byId("new").addEventListener("click", () => {
    setTopic(null);
    turns.replaceChildren();
    form.reset();
    examples.hidden = false;
    byId("new").hidden = true;
    status.textContent = "";
    input.focus();
  });
  form.addEventListener("submit", event => {
    event.preventDefault();
    const question = input.value.trim();
    if (!question) return;
    try {
      const report = previousTopic ? ask_followup(question, previousTopic) : ask_question(question);
      render(question, report, verify_answer);
      status.textContent = "";
    } catch {
      setTopic(null);
      status.textContent = "Soru işlenemedi. Lütfen tekrar dene.";
    }
  });
  form.querySelector("fieldset").disabled = false;
  examples.hidden = false;
  status.textContent = "";
}

start().catch(() => {
  status.textContent = "Kaynaklar yüklenemedi. Lütfen sayfayı yenile.";
});
