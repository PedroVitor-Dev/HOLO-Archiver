<div align="center" dir="rtl">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/Logo%20branco%20SF.png">
  <img alt="شعار HOLO Archiver" src="assets/logo/Logo%20preto%20SF.png" width="140" height="140">
</picture>

# HOLO Archiver

**أداة أرشفة مفتوحة المصدر تضغط الملفات، وتُفتح كمجلد، وتتعافى من التلف بنفسها. تعمل دون اتصال بالكامل.**

[![الإصدار](https://img.shields.io/github/v/release/PedroVitor-Dev/HOLO-Archiver?color=2f6feb)](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest)
[![الترخيص AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-blue)](LICENSE)
![المنصات](https://img.shields.io/badge/platforms-Windows%20%7C%20Linux%20%7C%20macOS-555)

[English](README.en.md) · [简体中文](README.zh-Hans.md) · [हिन्दी](README.hi.md) · [Español](README.es.md) · **العربية** · [Français](README.fr.md) · [বাংলা](README.bn.md) · [Português](README.md)

[الموقع](https://pedrovitor-dev.github.io/HOLO-Archiver/ar/) · [التنزيل](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest) · [التوثيق](docs/README.md#العربية) · [المساهمة](CONTRIBUTING.md)

</div>

<div dir="rtl">

> هذه ترجمة آلية بانتظار مراجعة متحدث أصلي. يتوفر الموقع وسطر الأوامر وHOLO Studio وقائمة المستكشف وقوائم الألعاب المعاد تصريفها بالعربية؛ أما التوثيق التقني فبالبرتغالية. [اللغات](docs/i18n.md)

## ماذا يفعل

- **التعافي من التلف.** تحمل كل مجموعة يصل حجمها إلى 2 MiB رموز إصلاح RaptorQ. تعيد الحماية *العادية* بناء نحو 10% من كل مجموعة، و*العالية* نحو 33%. يُحفظ الفهرس في نسختين. يكتب `heal` نسخة مُصلَحة، ويُصدِّر `salvage` كل ما بقي سليمًا.
- **سلامة مُتحقق منها.** تُفحص كل كتلة في ملف `.holo` بخوارزمية BLAKE3. يعيد HOLO البايتات الأصلية تمامًا أو يُبلغ عن المشكلة، ولا يسلّم ملفًا تالفًا على أنه سليم أبدًا.
- **يُفتح كمجلد.** يعرض HOLO Studio لنظام Windows الأرشيف بشجرة وأعمدة ومعاينة للنصوص والصور والفيديو والصوت، ويقرأ الكتل التي يحتاجها فقط دون استخراج كل شيء.
- **يُركَّب كمحرك أقراص.** افتح مقاطع الفيديو والمستندات وقواعد بيانات SQLite مباشرة من محرك أقراص افتراضي. يستخدم Studio على Windows برنامج WinFsp، ويتيح سطر الأوامر [تركيبًا قابلًا للتعديل](docs/cli.md#editar-pela-unidade) عبر WinFsp أو FUSE.
- **البحث داخل الأرشيف.** بحث عن النص المطابق، وبحث دلالي دون اتصال حسب المفاهيم، مع فهرس اختياري يُحفظ داخل `.holo` نفسه.
- **ضغط تكيفي.** تقسيم FastCDC وإزالة التكرار، وفروق بين الكتل المتشابهة، وZstd مع القواميس، ومُرمِّز حسابي بمتنبئ إحصائي. يختار المحرك أفضل مسار لكل كتلة.
- **أرشيفات الأدوات الأخرى.** افتح ملفات ZIP و7z وRAR وTAR.GZ وتصفحها واختبرها واستخرجها في Studio. ويُصدِّر سطر الأوامر أيضًا إلى ZIP و7z، حتى في أجزاء. [التنسيقات](docs/compatibilidade.md)
- **السجل في الأرشيف نفسه.** أضف لقطات تزايدية واستعد الإصدارات السابقة دون الاحتفاظ بنسخة كاملة من كل مجلد. [اللقطات](docs/snapshots.md)
- **مدمج في Windows.** تقدم القائمة الفرعية **HOLO** في مستكشف الملفات نافذة ضغط وإجراءً سريعًا للتحديد كله. في Windows 11 تجدها ضمن **إظهار المزيد من الخيارات**.

**عن الحجم:** ما زال RAR اليوم يُنتج أرشيفات أصغر في معظم أنواع الملفات التي قسناها. الهدف أن نكون أصغر بنسبة 25% على الأقل في النصوص والشيفرات والسجلات مع إبقاء الحماية. كل القياسات، بما فيها حالات التأخر، منشورة في [Desempenho contra o RAR](docs/desempenho-contra-rar.md).

## البدء السريع

نزّل `HOLO-Studio-Setup.exe` لنظام Windows، أو حزمة سطر الأوامر `holo` لأنظمة Windows x64 وLinux x64 وmacOS بمعالج Apple Silicon. يرافق كل ملف منشور ملفُ `.sha256` للتحقق من التنزيل. [الموقع](https://pedrovitor-dev.github.io/HOLO-Archiver/ar/#download) · [أحدث إصدار](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest)

</div>

```sh
holo pack Documents documents.holo        # ضغط مع الحماية العادية
holo list documents.holo --long           # عرض المحتوى دون استخراج
holo search documents.holo "فاتورة"        # البحث داخل الأرشيف
holo verify documents.holo                # التحقق من السلامة
holo heal documents.holo repaired.holo    # كتابة نسخة مُصلَحة
holo language set ar                      # رسائل سطر الأوامر بالعربية
```

<div dir="rtl">

للبناء من المصدر، ثبّت [Rust](https://rustup.rs) ثم شغّل `cargo build --locked --release`.

## تحليل الملفات الثنائية ونقل الألعاب

يفحص Reverse Engine الملفات الثنائية وحاويات الألعاب من سطر الأوامر أو من Studio، بما في ذلك العناصر داخل `.holo`. على Windows x64، ينشئ معالج **إعادة الترجمة** برامج تعمل دون اتصال لجهازي **Game Boy Advance** و**Nintendo 64** باستخدام نسخة ROM الأصلية الخاصة بك، مع قائمة قابلة للتخصيص وأزرار تحكم قابلة لإعادة التعيين وتسريع 4× مع الصوت و12 خانة حفظ. [Reverse Engine](docs/REVERSE_ENGINE.md)

## المساهمة

الاختبار بمجلداتك الخاصة والإبلاغ عن الحجم والسرعة لا يقل قيمة عن كتابة الشيفرة. نرحب بالمساهمة في Rust (المحرك) وC#/WPF (Studio) والتوثيق والترجمة والتصميم. إن كانت العربية لغتك الأم، فمراجعة ترجمة هذه الصفحة والموقع مساعدة كبيرة. ابدأ بـ[دليل المساهمة](CONTRIBUTING.md) ووسم [`good first issue`](https://github.com/PedroVitor-Dev/HOLO-Archiver/labels/good%20first%20issue)، والتزم بـ[قواعد السلوك](CODE_OF_CONDUCT.md). أبلغ عن الثغرات الأمنية بشكل خاص كما توضح [سياسة الأمان](SECURITY.md).

## الترخيص

[GNU Affero General Public License v3.0 only](LICENSE). يجب على النسخ المعدلة التي تُوزَّع أو تُقدَّم للآخرين عبر الشبكة أن تحافظ على الترخيص نفسه وأن تنشر شيفرتها المصدرية. صدرت الإصدارات حتى 1.1.2 بترخيص GPL-3.0-only.

</div>
