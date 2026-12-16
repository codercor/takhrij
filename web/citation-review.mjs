// The verifier checks Arabic matn. A valid reference alone cannot verify
// the English prose beside it. Keep comparisons separate from engine matches.
const reference = /\b(?:qur['’]?an\s*#?\s*(\d{1,4})\s*:\s*(\d{1,5})|(?:sahih\s+)?(?:al[- ]?)?(bukhari|muslim)\s*(?:hadith\s*)?(?:no\.?\s*|#|:)?\s*(\d{1,6}(?:\.\d+|[a-z])?))(?![\w.]*\w)/gi;
const words = text => text.toLowerCase().match(/[a-z]+(?:['’][a-z]+)?/g) || [];

// Require the same clause opening on both sides of a missing negative.
// Other translations and paraphrases should go to comparison, never pass.
function missingNegative(prose, translation) {
  const input = ' ' + words(prose).join(' ') + ' ';
  for (const clause of translation.split(/[.!?;:]/)) {
    const tokens = words(clause);
    for (let i = 2; i + 2 < tokens.length; i++) {
      if (!['no', 'not', 'never'].includes(tokens[i])) continue;
      const phrase = tokens.slice(0, i).concat(tokens.slice(i + 1, i + 5));
      if (input.includes(' ' + phrase.join(' ') + ' ')) return tokens[i];
    }
  }
}

function compare(match, prose, api) {
  const [, chapter, verse, book, number] = match;
  const title = chapter ? 'Quran ' + chapter + ':' + verse : book + ' #' + number;
  const base = { title, title_tr: title, code: 'CITATION-UNVERIFIED', severity: 'warning' };
  if (chapter) {
    const record = Number(verse) <= 65535 && api.lookup_quran(Number(chapter), Number(verse))?.verse;
    if (!record?.text_en) return;
    const negative = missingNegative(prose, record.text_en);
    return {
      ...base,
      ...(negative ? { code: 'QUR-NEGATION-OMITTED', severity: 'error' } : {}),
      message_en: negative
        ? 'Possible missing “' + negative + '”. Check the meaning against Pickthall before quoting.'
        : 'English wording not verified. Compare it with the Pickthall translation.',
      message_tr: negative
        ? '“' + negative + '” olumsuzluğu eksik olabilir. Anlamı Pickthall çevirisiyle karşılaştırın.'
        : 'İngilizce metin doğrulanmadı. Pickthall çevirisiyle karşılaştırın.',
      comparison: record.text_en,
    };
  }
  const records = api.lookup_hadith_all(book.toLowerCase(), number, 'default')?.records;
  if (!records?.length) return;
  return {
    ...base,
    message_en: 'Citation found. The English wording has not been verified against the Arabic source.',
    message_tr: 'Kaynak bulundu. İngilizce metin Arapça kaynağa göre doğrulanmadı.',
    comparison: records.map(r => r.text_ar).join('\n'),
  };
}

export function reviewCitations(text, report, api) {
  const diagnostics = [...report.diagnostics];
  const matches = [...text.matchAll(reference)];
  const seen = new Set();
  for (const [i, match] of matches.entries()) {
    const start = match.index + match[0].length;
    const after = text.slice(start, matches[i + 1]?.index);
    const prev = matches[i - 1];
    const before = text.slice(prev ? prev.index + prev[0].length : 0, match.index);
    const prose = words(after).length >= 3 ? after : before;
    if (words(prose).length < 3) continue;
    const item = compare(match, prose, api);
    if (!item || seen.has(item.title + item.code)) continue;
    seen.add(item.title + item.code);
    diagnostics.push(item);
    if (seen.size === 12) break;
  }
  const added = diagnostics.slice(report.diagnostics.length);
  const errors = added.filter(d => d.severity === 'error').length;
  const rank = { error: 0, warning: 1, info: 2, verified: 3 };
  diagnostics.sort((a, b) => (rank[a.severity] ?? 2) - (rank[b.severity] ?? 2));
  return {
    ...report, diagnostics,
    error_count: report.error_count + errors,
    warning_count: report.warning_count + added.length - errors,
    verdict: report.error_count || errors ? 'flagged' : added.length ? 'caution' : report.verdict,
  };
}
