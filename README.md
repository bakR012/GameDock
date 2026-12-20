# GameDock

شريط ألعاب لسطح مكتب ويندوز بواجهة عربية وإنجليزية. تجد المثبّت في صفحة Releases. عند تحديث التطبيق، أغلق الشريط وشغّل المثبّت الجديد.

يكتشف الألعاب من Steam وEpic وXbox وRiot ويضم اختصارات مجلد الألعاب السابق. يتعرف أيضًا على بعض الألعاب المستقلة من اختصارات سطح المكتب. تتم مراقبة تغييرات ملفات المكتبة أثناء التشغيل.

## عدّاد الإطارات

فعّل **عدّاد الإطارات** من **الإعدادات ← الألعاب** واختر أعلى اليسار أو أعلى اليمين. إذا احتاج ويندوز إذن القياس، اضغط **إعداد العدّاد** مرة واحدة. يثبت GameDock مكوّنًا محليًا يعمل عند الحاجة بحساب LocalService. يبقى الإعداد بعد إعادة تشغيل الجهاز، ويعمل من دون إنترنت. يمكن إزالته مع GameDock أو الاحتفاظ به إذا كان حساب آخر يستخدمه.

يدير Rust نافذة العدّاد بشكل مستقل عن الشريط. يعرض الرقم الأبيض إطارات اللعبة المقاسة في الثانية. تعني الشرطة أن القياس غير متاح. خارج الألعاب، يبيّن Hz تردد الشاشة النشطة الذي اختاره Windows. عند عرض فيديو بملء الشاشة يحاول GameDock إخفاء العدّاد حسب المشغّل أو أزرار الفيديو المتاحة في المتصفح. قد تحجب بعض الألعاب العدّاد الخارجي في وضع ملء الشاشة الحصري.

عند أول تشغيل، يظهر الشريط أسفل سطح المكتب وخلف نوافذ التطبيقات. لإبقائه فوق التطبيقات، فعّل خيار «دائمًا في المقدمة» في الإعدادات العامة. يبقى اختيار المستخدم المحفوظ ساريًا بعد التحديث.

## التحديث من داخل التطبيق

افتح **الإعدادات ← عن التطبيق** ثم **تحديث وإعادة تشغيل**. ينزّل GameDock مثبّت الإصدار المستقر من مستودع bakR012/GameDock، ويتحقق من الحجم وبصمة SHA-256 التي نشرها GitHub قبل إغلاق الدوك. عند فشل تشغيل الإصدار الجديد، يستعيد المحدّث النسخة السابقة. تتطلب النسخ الأقدم من 1.12.0 تثبيت هذه النسخة يدويًا أول مرة.

## البناء والإصدار

من **الإعدادات ← عن التطبيق** يمكنك التحقق من الإصدار المنشور وفتح صفحة التحديث. تعرض **المكتبة** مصدر الألعاب والعناصر المثبّتة. من **الألعاب ← Minecraft** اختر لانشرًا مثبّتًا أو حدّد ملفه من جهازك. يحفظ الدوك اختيارك ويعرض اللعبة بأيقونة Minecraft.

على ويندوز شغّل `GameDock\Build-Release.cmd` لبناء التطبيق والمثبّت باستخدام Rust وWindows SDK وPowerShell 7 و.NET Framework. يجهّز `tools\Stage-Release.ps1` أرشيفًا نظيفًا للمصدر، ويفحص المثبّت ويحفظ بصمات الملفات. يحتاج اختبار التفعيل إلى Node.js 24. يشغّل مسار الإصدار على GitHub اختبارات البناء قبل النشر.

## الترخيص

حقوق شيفرة GameDock © 2026 bakR. تُوزّع الشيفرة بموجب GNU GPL الإصدار الثالث (GPL-3.0-only). يتوفر النص الكامل في [LICENSE](LICENSE). أيقونة Minecraft مملوكة لأصحابها ومستثناة من ترخيص الشيفرة.

## إعدادات 1.14.0

- اليسار على أيقونة الساعة أو ⋯ يفتح الإعدادات. اليمين يعرض إعادة التشغيل والخروج. زر × يغلق الإعدادات فقط.
- يمكنك نقل الشريط بين حواف الشاشة وتبقى الإعدادات في مكانها. يأتي خيار «التشغيل مع Windows» تحت موضع الشريط مباشرة.
- يتبع المظهر الافتراضي وضع ويندوز الفاتح أو الداكن ويستخدم لون التمييز الذي اخترته في النظام. إذا احتفظت بمظهرك السابق، يمكنك اختيار Windows من المظهر العادي.
- يؤجّل وضع اللعب عمليات الخلفية عند اكتشاف اللعبة ويخفي الشريط عن شاشتها. يبقى عدّاد FPS اختياريًا.
- جرّب AquaDrift وPixel Forge في المظهر. لا تحتاج النسخة المجانية إلى حساب. تُظهر المعاينات المظهر وحده. تتحرك أسماك الحوض عند تنشيط الصفحة والسماح بالحركة في ويندوز. الشراء معطّل. الأسعار المقترحة 1.99 دولار للحوض و0.99 دولار لإطارات البكسل. راجع [ملف المتجر](store/README.md).

## Windows build

Use **GameDock → Settings → Appearance** to preview Standard, AquaDrift and Pixel Forge. Preview motion pauses when the page leaves view or Windows animations are off. Standard is free. Checkout is disabled. The public package contains 15 small preview sheets. Full appearance packs stay outside the public build.

Under **Games**, turn on **FPS counter** and choose either upper corner. A white number shows measured game FPS. A dash indicates missing samples. Outside games the configured refresh rate of the active monitor is labelled Hz. Fullscreen video detection is approximate. Some exclusive fullscreen games hide external overlays. Windows may ask for one-time setup of the optional local frame service.

Run `GameDock\Build-Release.cmd` for the Windows app and installer. Run `tools\Stage-Release.ps1 -Replay` for a checked source archive, installer and SHA-256 list. The [Rust host](native/README.md) runs the standard dock and counter. Keep GameDock.Desktop.exe alongside it for library discovery, settings and compatibility layouts. See [release notes](RELEASE-1.14.0.md) for details.

## Ideas for later

- Hytale: optional **Continue last local world** launch action. Verify a reliable direct launch with two different saves before adding the setting.
