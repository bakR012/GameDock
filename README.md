# GameDock

شريط ألعاب لسطح مكتب ويندوز بواجهة عربية وإنجليزية. تجد المثبّت في صفحة Releases. عند تحديث التطبيق، أغلق الشريط وشغّل المثبّت الجديد.

يكتشف الألعاب من Steam وEpic وXbox وRiot ويضم اختصارات مجلد الألعاب السابق. يتعرف أيضًا على بعض الألعاب المستقلة من اختصارات سطح المكتب. تتم مراقبة تغييرات ملفات المكتبة أثناء التشغيل.

## عدّاد الإطارات

فعّل **عدّاد الإطارات** من **الإعدادات ← الألعاب** واختر أعلى اليسار أو أعلى اليمين. إذا احتاج ويندوز إذن القياس، اضغط **إعداد العدّاد** مرة واحدة. يثبت GameDock مكوّنًا محليًا يعمل عند الحاجة بحساب LocalService. يبقى الإعداد بعد إعادة تشغيل الجهاز، ويعمل من دون إنترنت. يمكن إزالته مع GameDock أو الاحتفاظ به إذا كان حساب آخر يستخدمه.

يظل الرقم في زاوية الشاشة النشطة. عند غياب بيانات اللعبة يعرض عدد الإطارات التي يركّبها ويندوز في الثانية، وقد يكون صفرًا على سطح مكتب ساكن. يحاول إخفاء الرقم عند عرض فيديو بملء الشاشة اعتمادًا على اسم المشغّل أو عنوان المتصفح. يتعرّف GameDock على نافذة مباراة League of Legends بشكل منفصل عن الردهة. في ملء الشاشة الحصري قد تحجب اللعبة العدّاد الخارجي؛ ويمكن استخدام Ctrl+F داخل المباراة لإظهار عدّاد League المدمج.

عند أول تشغيل، يظهر الشريط أسفل سطح المكتب وخلف نوافذ التطبيقات. لإبقائه فوق التطبيقات، فعّل خيار «دائمًا في المقدمة» في الإعدادات العامة. يبقى اختيار المستخدم المحفوظ ساريًا بعد التحديث.

## التحديث من داخل التطبيق

افتح **الإعدادات ← عن التطبيق** ثم **تحديث وإعادة تشغيل**. ينزّل GameDock مثبّت الإصدار المستقر من مستودع bakR012/GameDock، ويتحقق من الحجم وبصمة SHA-256 التي نشرها GitHub قبل إغلاق الدوك. عند فشل تشغيل الإصدار الجديد، يستعيد المحدّث النسخة السابقة. تتطلب النسخ الأقدم من 1.12.0 تثبيت هذه النسخة يدويًا أول مرة.

## البناء والإصدار

من **الإعدادات ← عن التطبيق** يمكنك التحقق من الإصدار المنشور وفتح صفحة التحديث. تعرض **المكتبة** مصدر الألعاب والعناصر المثبّتة. من **الألعاب ← Minecraft** اختر لانشرًا مثبّتًا أو حدّد ملفه من جهازك. يحفظ الدوك اختيارك ويعرض اللعبة بأيقونة Minecraft.

على ويندوز شغّل `GameDock\Build-Release.cmd` لبناء التطبيق والمثبّت باستخدام .NET Framework. يجهّز `tools\Stage-Release.ps1` أرشيفًا نظيفًا للمصدر، ويفحص المثبّت ويحفظ بصمات الملفات. يحتاج اختبار التفعيل إلى Node.js 24. يشغّل مسار الإصدار على GitHub اختبارات البناء قبل النشر.

## الترخيص

حقوق شيفرة GameDock © 2026 bakR. تُوزّع الشيفرة بموجب GNU GPL الإصدار الثالث (GPL-3.0-only). يتوفر النص الكامل في [LICENSE](LICENSE). أيقونة Minecraft مملوكة لأصحابها ومستثناة من ترخيص الشيفرة.

## إعدادات 1.13.1

- اليسار على أيقونة الساعة أو ⋯ يفتح الإعدادات. اليمين يعرض إعادة التشغيل والخروج. زر × يغلق الإعدادات فقط.
- يمكنك نقل الشريط بين حواف الشاشة وتبقى الإعدادات في مكانها. يأتي خيار «التشغيل مع Windows» تحت موضع الشريط مباشرة.
- يتبع المظهر الافتراضي وضع ويندوز الفاتح أو الداكن ويستخدم لون التمييز الذي اخترته في النظام. إذا احتفظت بمظهرك السابق، يمكنك اختيار Windows من المظهر العادي.
- يؤجّل وضع اللعب عمليات الخلفية عند اكتشاف اللعبة ويخفي الشريط عن شاشتها. يبقى عدّاد FPS اختياريًا.
- جرّب AquaDrift وPixel Forge في المظهر. لا تحتاج النسخة المجانية إلى حساب. تُظهر المعاينات المظهر وحده. تتحرك أسماك الحوض عند تنشيط الصفحة والسماح بالحركة في ويندوز. الشراء معطّل. الأسعار المقترحة 1.99 دولار للحوض و0.99 دولار لإطارات البكسل. راجع [ملف المتجر](store/README.md).

## Windows build

Use **GameDock → Settings → Appearance** to preview Standard, AquaDrift and Pixel Forge. Preview motion pauses when the page leaves view or Windows animations are off. Standard is free. Checkout is disabled. The public package contains 15 small preview sheets. Full appearance packs stay outside the public build.

Under **Games**, turn on **FPS counter** and choose either upper corner. The white number shows game frames when available and Windows composition frames otherwise. Fullscreen video detection is approximate. Some exclusive fullscreen games hide external overlays. Windows may ask for one-time setup of the optional local frame service.

Run `GameDock\Build-Release.cmd` for the Windows app and installer. Run `tools\Stage-Release.ps1 -Replay` for a checked source archive, installer and SHA-256 list. The [Rust prototype](native/README.md) is independent of the 1.13.1 application. See [release notes](RELEASE-1.13.1.md) for details.

## Ideas for later

- Hytale: optional **Continue last local world** launch action. Verify a reliable direct launch with two different saves before adding the setting.
