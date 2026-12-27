## GameDock 1.14.9

- Open **Brightness** to adjust a display or all supported displays together. GameDock saves successful hardware changes locally. Enable **Start with Windows** to restore at sign-in. If a monitor is unavailable, check its DDC/CI setting and select **Refresh**.
- **General → Performance** now has a scrollable game picker, a larger preview and simpler controls. Choosing a game edits its position. GameDock switches automatically as you play. Some games need Borderless mode.
- **Appearance** keeps global dock controls outside store previews. AquaDrift and Pixel Forge have updated artwork and motion. Already owned themes skip purchase and activation.
- Drag to reorder at the edges, or drop onto the desktop for a shortcut. Windows grid and automatic arrangement can affect placement. The original target is preserved.

**Unsigned Windows build.** Windows may report an unknown publisher. Check the setup file against SHA256SUMS.txt and verify the build using GitHub CLI.

~~~
gh attestation verify GameDock-Setup-1.14.9.exe -R bakR012/GameDock
~~~

The public app uses Windows frame measurement. The optional local NVIDIA SDK experiment is excluded.

## تحديث GameDock 1.14.9

- من «السطوع» اضبط كل شاشة على حدة أو كل الشاشات المدعومة معاً. فعّل «تشغيل مع ويندوز» لاستعادة السطوع عند تسجيل الدخول. إذا تعذّرت القراءة، تحقّق من DDC/CI في قائمة الشاشة ثم اضغط «تحديث».
- مرّر قائمة ألعاب الدوك في «عام ← الأداء» لتعديل موضع الشريط. يختار التطبيق الموضع تلقائياً أثناء اللعب. بعض الألعاب تحتاج إلى وضع بلا حدود.
- تبقى إعدادات الحجم وعدد الأيقونات في «المظهر» خارج معاينة المتجر. حسّنا حركة AquaDrift وتفاصيل Pixel Forge وعرض الشراء والملكية.
- اسحب لترتيب الألعاب، أو أفلت على سطح المكتب لاستعادة اختصار مع حفظ الأصل. يراعي الموضع إعدادات ترتيب ويندوز.

المثبّت غير موقّع بشهادة ناشر ويندوز. يتوفر إثبات بناء GitHub وبصمات SHA-256 للمراجعة.