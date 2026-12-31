# GameDock 1.16.0

- **Library** now checks local Heroic and Legendary install records for Windows games with a usable executable. Rescan to review them. Some titles still need their launcher. Detection handles versioned folders and filters more helpers.
- **Launching games** uses the desktop shell when available, with a fallback if Explorer is unavailable. GameDock avoids reopening an already running Blitz companion. In Task Manager, expand a group to see each app’s own memory usage.
- **Black Hole** shares the disk geometry between matching docks on multiple displays and stores each animated pixel in 24 bytes instead of 32. Each monitor keeps its own interactive frame.
- **General → Performance** can show the last FPS reading and source for a detected game. The counter now checks other adapters when the display adapter is unavailable and looks for the rendering process of hosted Windows games. If Windows has no reading and RivaTuner Statistics Server is already running, GameDock can use its recent FPS sample for the same process. No extra installation is required.

Some games still need Windows frame-event access or Borderless mode. Use the optional setup in Performance if access is blocked. GameDock never substitutes monitor refresh for a missing FPS reading.

Unsigned Windows build. The release includes SHA-256 checksums and GitHub build provenance.

## العربية

- أعد فحص المكتبة لمراجعة ألعاب ويندوز المثبّتة عبر Heroic وLegendary. تحسّن اكتشاف المجلدات التي تتضمّن نقاطاً واستبعاد أدوات التثبيت. بعض الألعاب تحتاج إلى مشغّلها الأصلي.
- يتولّى سطح مكتب ويندوز فتح الألعاب عند توفّره. يتجنب GameDock طلب تشغيل Blitz مجدداً إذا كان يعمل. في مدير المهام وسّع المجموعة لمعرفة ذاكرة كل تطبيق على حدة.
- تتشارك الشاشات التي تستخدم نفس مظهر الثقب الأسود بيانات القرص، وانخفض حجم بيانات النقطة المتحركة من ٣٢ إلى ٢٤ بايت.
- من «عام ← الأداء» يمكنك مراجعة آخر قراءة للإطارات ومصدرها في الألعاب المكتشفة. تحسّن اختيار بطاقة الرسوميات وعملية العرض. يمكن استخدام قراءة RTSS الحديثة لنفس اللعبة عند توفرها إذا لم تصل قراءة من ويندوز.

لا تحتاج إلى تنزيل أداة فحص. قد تتطلّب بعض الألعاب إذن أحداث الإطارات من صفحة الأداء أو وضع النافذة بلا حدود. المثبّت غير موقّع بشهادة ناشر ويندوز.
