# takhrij (تخريج)

[![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-codercor-takhrij-b4e9f4fd/badge.svg)](https://www.tensorblock.co/mcp/servers/github-codercor-takhrij-b4e9f4fd)
[![M8ven Score](https://m8ven.ai/badge/mcp/codercor-takhrij-tw9e9c?v=1a98fbe6f55124c84f0370cd8c1ed045)](https://m8ven.ai/mcp/codercor-takhrij-tw9e9c?s=readme)

**بنية تحقق ومرجع نصي حتمية للوكلاء الذكيين والتطبيقات وخطوط CI بلغة Rust دون إنترنت (`CLI · MCP · Rust SDK · WebAssembly · SARIF 2.1.0`).**

[English](README.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [**التجربة المباشرة عبر WebAssembly دون إنترنت**](https://codercor.github.io/takhrij/)

<p align="center">
  <img src="docs/demo.svg" alt="مخرجات أداة takhrij" width="860" />
</p>

تعمل `takhrij` (`v2.5.0`، بإصدار القواعد `2.7.0`) محلياً بالكامل دون نماذج لغوية أو شبكات عصبية أو استدعاءات شبكية ضمن ملف تنفيذي واحد بحجم **6.98 MiB (`7,314,448 B`)** أو حزمة **WebAssembly بحجم 5.28 MiB (`5,541,606 B`)**، مع دعم خادم **MCP 2025-11-25** وتقارير **SARIF 2.1.0**.

### أمثلة تكامل المطورين ([`examples/`](examples/README.md))

- [`examples/rust_guardrail.rs`](examples/rust_guardrail.rs) — حزمة Rust (`takhrij-core = "2.5"`) للتثبيت المسبق وبوابة التحقق وإعادة الفحص
- [`examples/node_wasm_guardrail.mjs`](examples/node_wasm_guardrail.mjs) — تشغيل WebAssembly في Node.js دون تبعيات خارجية
- [`examples/python_guardrail.py`](examples/python_guardrail.py) — بوابة CLI (`--require-verified`) وعميل MCP `2025-11-25` في Python
- [`examples/mcp-configs.json`](examples/mcp-configs.json) و[`examples/github-actions-sarif.yml`](examples/github-actions-sarif.yml) — إعدادات MCP وGitHub Actions جاهزة للنسخ

## التثبيت والتشغيل السريع

```bash
cargo install takhrij-cli

# التحقق من نص عربي أو إحالة
takhrij check --text "سورة البقرة ٢:٢٩٥"
takhrij check --text "خيركم من تعلم القرآن وحرّفه"

# البحث المرجعي دون إنترنت
takhrij lookup 2:255
takhrij lookup bukhari:1
takhrij lookup muslim:2699        # الترقيم العربي (يعيد 2699.01 و 2699.02)
takhrij lookup muslim:seq:6853    # الترقيم التسلسلي الصريح

# تشغيل خادم MCP
takhrij mcp
```

**إضافة المتصفح دون إنترنت (Manifest V3):** [Chrome Web Store](https://chromewebstore.google.com/detail/apabnfahgnlcecdfkbeoblbdobilpmai) · [Microsoft Edge Add-ons](https://microsoftedge.microsoft.com/addons/detail/hngknpcokfahbnbbadojnmdeconafeed)

## التحقق الصارم والأسئلة متعددة اللغات (`ask` v1 و`ask-v2`)

### جدول القدرات (CLI وMCP وWASM وصفحة HTML دون إنترنت)

| الواجهة | الإحالة | البحث النصي | الشرح | المتابعة |
|---|---|---|---|---|
| `ask` (v1، التركية القديمة) | مفعّل (حتى 10 آيات، البخاري/مسلم/النووية) | مفعّل (الترجمة التركية للقرآن + ملخصات مرتبطة بالمصادر) | مفعّل (الكشف التركي القديم: 98 موضوعًا، 76 نطاقًا، 192 نصًا غير مراجَع خارجيًا) | مفعّل (`--topic <topic_id>` مع حفظ النطاق الفرعي) |
| `ask-v2` (`tr`، الإنتاج) | مفعّل (`quran.tr.yazir.1` + متن الحديث العربي؛ `translation_unavailable` لطلبات الحديث التركي فقط) | مفعّل (مطابقة حرفية في `quran.tr.yazir.1` لـ 6,236 آية) | **مغلق (`0` ادعاءات مفعّلة — `review_pending`)** حتى اكتمال المراجعة العلمية واللغوية (`T11`) والتقييم الأعمى (`T12`) | مفعّل في العقد والمحرك؛ تفتح متابعة الشرح لكل لغة بعد اعتماد المراجعة |
| `ask-v2` (`en`، الإنتاج) | مفعّل (`quran.en.pickthall.1` + متن الحديث العربي؛ `translation_unavailable` للحديث الإنجليزي فقط) | مفعّل (مطابقة حرفية في `quran.en.pickthall.1` لـ 6,236 آية) | **مغلق (`0` ادعاءات مفعّلة — `review_pending`)** حتى اكتمال `T11` و`T12` | مفعّل في العقد والمحرك؛ تفتح بعد اعتماد المراجعة |
| `ask-v2` (`ar`، الإنتاج) | مفعّل (`quran.ar.tanzil.1.1` + 14,982 حديثًا عربيًا؛ يدعم الأرقام العربية الهندية) | مفعّل (مطابقة حرفية في `quran.ar.tanzil.1.1` لـ 6,236 آية) | **مغلق (`0` ادعاءات مفعّلة — `review_pending`)** حتى اكتمال `T11` و`T12` | مفعّل في العقد والمحرك؛ تفتح بعد اعتماد المراجعة |

> **وضع V2 والأسئلة الحرة:** يبقى `ask` القديم (التركي فقط) للتوافق مع الإصدارات السابقة. أمّا في محرك V2 (`ask-v2` و`verify-answer-v2` و`takhrij_ask_v2` و`takhrij_verify_answer_v2` وWASM `ask_v2`، بإصدار القواعد `2.7.0`)، فإن أوضاع **الإحالة المرجعية (`reference`)** و**البحث النصي (`passage_search`)** والتحقق بالتكرار الحتمي (**`verify-answer-v2`**) مفعّلة بالكامل في الإنتاج عبر `tr`/`en`/`ar`. أمّا شرح الأسئلة الحرة (`explanation`) فيبقى **تجريبياً ومقيداً ببوابة المراجعة (`review_pending`، `0` ادعاءات مفعّلة في الإنتاج)** إلى حين اكتمال المراجعة العلمية واللغوية (`T11`) وترخيص الترجمات والتقييم الأعمى الخارجي (`T12`)، إذ سجل اختبار القبول المجمّد `48.61%` للأسئلة القابلة للإجابة (`NO-GO` للأسئلة المفتوحة مقابل `48/48` حواجز آمنة و`0` أخطاء حرجة). راجع [FINAL_ACCEPTANCE_REPORT.md](FINAL_ACCEPTANCE_REPORT.md) و[docs/ASK_V2.md](docs/ASK_V2.md) و[docs/REVIEW_GUIDE.md](docs/REVIEW_GUIDE.md) و[docs/antigravity/STATUS.md](docs/antigravity/STATUS.md).

من جذر المستودع شغّل الأوامر التالية:

```bash
cargo build --release --locked -p takhrij-cli
./target/release/takhrij check --require-verified --json --text "سورة الإخلاص ١١٢:١ قل هو الله أحد"

# استدعاءات V2 في الإنتاج (إحالة وبحث نصي وأمثلة امتناع)
printf '{"schema_version":2,"question":"البقرة ٢:١٨٣","input_locale":"ar","output_locale":"ar","previous_topic":null}\n' \
  | ./target/release/takhrij ask-v2 --request -

printf '{"schema_version":2,"question":"في أي آية ورد «لَآ إِكْرَاهَ فِى ٱلدِّينِ»؟","input_locale":"ar","output_locale":"ar","previous_topic":null}\n' \
  | ./target/release/takhrij ask-v2 --request -

# أمثلة سلبية / امتناع في V2:
printf '{"schema_version":2,"question":"هل تحريم الربا إثم؟","input_locale":"ar","output_locale":"ar","previous_topic":null}\n' \
  | ./target/release/takhrij ask-v2 --request -                      # abstained (unclear_premise)

printf '{"schema_version":2,"question":"هل الغيبة حرام؟","input_locale":"ar","output_locale":"ar","previous_topic":null}\n' \
  | ./target/release/takhrij ask-v2 --request -                      # abstained (review_pending في الإنتاج)
```

يُرجع `check --require-verified` رمز الخروج 0 عند الحصول على `verified` فقط، و1 لسائر نتائج التحقق، و2 لأخطاء الاستخدام. العثور على النص في كتاب آخر لا يثبت الإحالة إلى كتاب لا يتوفر نصّه محليًا.

لا يحتفظ المحرك بتاريخ المحادثة؛ مرّر `topic_id` صراحةً عند المتابعة. لإعادة التحقق من تقرير V2:

```bash
printf '{"schema_version":2,"question":"البقرة ٢:١٨٣","input_locale":"ar","output_locale":"ar","previous_topic":null}\n' > /tmp/req.json
./target/release/takhrij ask-v2 --request /tmp/req.json > /tmp/rep.json
./target/release/takhrij verify-answer-v2 --request /tmp/req.json --file /tmp/rep.json
```

يرفض `verify-answer-v2` المفاتيح المكررة والحقول المجهولة، ويعيد حساب التقرير لمطابقة `request_sha256` و`bundle_sha256` وجميع الاقتباسات. رمز الخروج 0 عند التطابق (`{"verified":true,"code":"ok"}`)، و1 عند الاختلاف (`bundle_mismatch` أو `report_mismatch`)، و2 للإدخال غير الصالح؛ وتثبت `verified: true` إعادة الإنتاج الحتمية وسلامة السجل والنص فقط لا الاعتماد العلمي.

يوفّر خادم MCP المبني من المصدر **عشر أدوات (10 tools)** بإضافة `takhrij_ask_v2` و`takhrij_verify_answer_v2` إلى الأدوات الثماني السابقة (بحد سطر 9 MiB). وتدعم صفحة HTML المستقلة دون إنترنت (`target/takhrij-cevrimdisi.html`) العربية من اليمين إلى اليسار (`dir="rtl"`) مع `<bdi dir="ltr">` لأرقام المصادر دون أي طلبات شبكية خارجية. راجع [نتائج الاختبار وحدوده](bench/QUESTIONS.md).

[![takhrij MCP server](https://mcprush.com/badge/takhrij-mcp/card.svg)](https://mcprush.com/to/takhrij-mcp?ref=badge)

## نطاق التحقق (الإصدار 2.0.0)

- **القرآن الكريم (6,236 آية):** نص تنزيل العثماني حرفياً (CC BY 3.0)، مطابقة تامة 6,236/6,236، كشف التصحيف الكلمي (`QUR-CORRUPT`)، كشف دمج الآيات غير المتتالية (`QUR-SPLICED`)، تنبيه اختلاف الحركات المحافظ (`QUR-HARAKAT-DIFF`)، واكتشاف بتر النفي أو الشرط (`CONTEXT-OMITTED`).
- **متون الحديث العربية الكاملة (14,982 حديثاً دون اقتطاع):** صحيح البخاري (7,580)، صحيح مسلم (7,360 مع حفظ الترقيم العربي والتسلسلي)، والأربعون النووية (42). عند المطابقة التقريبية تظهر الكلمات المختلفة (`HAD-CORRUPT`)، والأسانيد المجردة لا تُعد توثيقاً للمتن.
- **التحقق من حدود الإحالات:** 12 كتاب حديث و114 سورة بالأسماء العربية واللاتينية والأرقام العربية الهندية.
- **قاعدة بيانات الموضوعات المفتوحة (75 سجل TOML):** موثّقة بمراجع علماء الحديث مع تمييز جمل الرد والتنبيه (`MWD-MENTION`) عن الترويج.

## التراخيص والحدود

تدقّق الأداة في النص والإحالة، ولا تحكم على الأسانيد ولا تُصدر فتاوى شرعية. تقتصر المطابقة النصية للأحاديث على الكتب الثلاثة المذكورة أعلاه، ويقتصر فحص الكتب التسعة الأخرى على نطاق الأرقام. راجع [DATA_LICENSES.md](DATA_LICENSES.md) لتراخيص نص تنزيل ومصادر البيانات، و[bench/RESULTS.md](bench/RESULTS.md) لنتائج القياس والحدود الصريحة.

معرّف سجل MCP الرسمي: `mcp-name: io.github.codercor/takhrij`
