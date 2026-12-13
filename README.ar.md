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

## نطاق التحقق (الإصدار 2.0.0)

- **القرآن الكريم (6,236 آية):** نص تنزيل العثماني حرفياً (CC BY 3.0)، مطابقة تامة 6,236/6,236، كشف التصحيف الكلمي (`QUR-CORRUPT`)، كشف دمج الآيات غير المتتالية (`QUR-SPLICED`)، تنبيه اختلاف الحركات المحافظ (`QUR-HARAKAT-DIFF`)، واكتشاف بتر النفي أو الشرط (`CONTEXT-OMITTED`).
- **متون الحديث العربية الكاملة (14,982 حديثاً دون اقتطاع):** صحيح البخاري (7,580)، صحيح مسلم (7,360 مع حفظ الترقيم العربي والتسلسلي)، والأربعون النووية (42). النصوص المحرّفة لا تُوثَّق أبداً بل تُظهر فرقاً كلمياً (`HAD-CORRUPT`)، والأسانيد المجردة لا تُعد توثيقاً للمتن.
- **التحقق من حدود الإحالات:** 12 كتاب حديث و114 سورة بالأسماء العربية واللاتينية والأرقام العربية الهندية.
- **قاعدة بيانات الموضوعات المفتوحة (75 سجل TOML):** موثّقة بمراجع علماء الحديث مع تمييز جمل الرد والتنبيه (`MWD-MENTION`) عن الترويج.

## التراخيص والحدود

هذه الأداة للتدقيق النصي والمرجعي فقط ولا تُصدر فتاوى شرعية. راجع [DATA_LICENSES.md](DATA_LICENSES.md) لتراخيص نص تنزيل ومصادر البيانات، و[bench/RESULTS.md](bench/RESULTS.md) لنتائج القياس والحدود الصريحة.

معرّف سجل MCP الرسمي: `mcp-name: io.github.codercor/takhrij`
