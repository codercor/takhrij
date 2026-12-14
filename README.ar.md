# takhrij (تخريج)

[![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-codercor-takhrij-b4e9f4fd/badge.svg)](https://www.tensorblock.co/mcp/servers/github-codercor-takhrij-b4e9f4fd)

**أداة تدقيق ومرجع نصي حتمي تعمل دون إنترنت بلغة Rust للتحقق من الآيات القرآنية، والأحاديث النبوية، وأخطاء الإحالة، والروايات الموضوعة المعروفة.**

[English](README.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [**التجربة المباشرة عبر WebAssembly دون إنترنت**](https://codercor.github.io/takhrij/)

<p align="center">
  <img src="docs/demo.svg" alt="مخرجات أداة takhrij" width="860" />
</p>

تعمل `takhrij` محلياً بالكامل دون أوزان نماذج لغوية أو استدعاءات شبكية ضمن ملف تنفيذي واحد بحجم **5.1 MB** أو حزمة **WebAssembly بحجم 4.0 MB**، مع دعم خادم **MCP 2025-11-25** وتقارير **SARIF 2.1.0**.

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

## التحقق الصارم والأسئلة بالتركية في نسخة المصدر

من جذر المستودع شغّل الأوامر التالية.

```bash
cargo build --release -p takhrij-cli
./target/release/takhrij check --require-verified --json --text "سورة الإخلاص ١١٢:١ قل هو الله أحد"
./target/release/takhrij ask "Gıybet haram mı?" --json
./target/release/takhrij ask "Tâhâ 20:25-28 ne diyor?"
```

يُرجع `check --require-verified` رمز الخروج 0 عند الحصول على `verified` فقط. ويُرجع 1 لسائر نتائج التحقق و2 لأخطاء الاستخدام. العثور على النص في كتاب آخر لا يثبت الإحالة إلى كتاب لا يتوفر نصّه محليًا.

يحلّل `ask` الأسئلة التركية بقواعد لغوية ويختار من [192 معلومة موثّقة في 98 موضوعًا](crates/takhrij-core/assets/facts.tr.json). يعمل محليًا دون نموذج لغوي كبير. لا يفهم كل صياغة ممكنة ولا يصدر فتاوى شخصية أو نصائح طبية.

- عند `status=answered` يبيّن `mode` نوع النتيجة. في `grounded_answer` يرتبط كل قول في `claims` بنص مقتبس حرفيًا في `anchor` وبموضع الدليل في `evidence` عبر `evidence_index` الذي يبدأ من الصفر.
- يعرض `reference` النص المطلوب برقمه. ويبحث `passage_search` عن كلمات في الترجمة التركية للقرآن، مثل `ara "karınca"`. يمكن البحث بالوصف في ملخصات تركية مرتبطة بالمصادر. تبقى `claims` فارغة في الحالتين. راجع [نتائج الاختبار وحدوده بالتركية](bench/QUESTIONS.md).
- عند `status=abstained` يبيّن `reason` سبب الامتناع وتبقى `claims` و`evidence` فارغتين. لا يعني ذلك انتفاء الدليل.

لا يحتفظ المحرك بتاريخ المحادثة. مرّر `topic_id` من الجواب السابق مع سؤال المتابعة. في هذا المثال يردّ المحرك بحديث البخاري رقم 13.

```bash
./target/release/takhrij ask "Kardeşlik ile ilgili delil var mı?" --json
q="Peki bununla ilgili hadis var mı?"
./target/release/takhrij ask "$q" --topic kardeslik --json |
  ./target/release/takhrij verify-answer "$q" --topic kardeslik
```

يعيد `verify-answer` حساب الجواب ومقارنة جميع حقوله. رمز الخروج 0 للمطابقة و1 للاختلاف أو الامتناع و2 للإدخال غير الصالح. تتحقق هذه العملية من قابلية إعادة إنتاج الجواب ولا تثبت صحة الاجتهاد أو هوية السؤال الأصلي.

يوفّر خادم MCP المبني من المصدر ثماني أدوات تشمل `takhrij_ask` و`takhrij_verify_answer`. أرسل `question` و`previous_topic` عند الحاجة، وأضف كائن الجواب الكامل في `report` عند التحقق.

## نطاق التحقق (الإصدار 2.0.0)

- **القرآن الكريم (6,236 آية):** نص تنزيل العثماني حرفياً (CC BY 3.0)، مطابقة تامة 6,236/6,236، كشف التصحيف الكلمي (`QUR-CORRUPT`)، كشف دمج الآيات غير المتتالية (`QUR-SPLICED`)، تنبيه اختلاف الحركات المحافظ (`QUR-HARAKAT-DIFF`)، واكتشاف بتر النفي أو الشرط (`CONTEXT-OMITTED`).
- **متون الحديث العربية الكاملة (14,982 حديثاً دون اقتطاع):** صحيح البخاري (7,580)، صحيح مسلم (7,360 مع حفظ الترقيم العربي والتسلسلي)، والأربعون النووية (42). عند المطابقة التقريبية تظهر الكلمات المختلفة (`HAD-CORRUPT`)، والأسانيد المجردة لا تُعد توثيقاً للمتن.
- **التحقق من حدود الإحالات:** 12 كتاب حديث و114 سورة بالأسماء العربية واللاتينية والأرقام العربية الهندية.
- **قاعدة بيانات الموضوعات المفتوحة (75 سجل TOML):** موثّقة بمراجع علماء الحديث مع تمييز جمل الرد والتنبيه (`MWD-MENTION`) عن الترويج.

## التراخيص والحدود

تدقّق الأداة في النص والإحالة، ولا تحكم على الأسانيد ولا تُصدر فتاوى شرعية. تقتصر المطابقة النصية للأحاديث على الكتب الثلاثة المذكورة أعلاه، ويقتصر فحص الكتب التسعة الأخرى على نطاق الأرقام. راجع [DATA_LICENSES.md](DATA_LICENSES.md) لتراخيص نص تنزيل ومصادر البيانات، و[bench/RESULTS.md](bench/RESULTS.md) لنتائج القياس والحدود الصريحة.

معرّف سجل MCP الرسمي: `mcp-name: io.github.codercor/takhrij`
