# GameDock 1.14.1

Download **GameDock-Setup-1.14.1.exe** for Windows x64. For manual upgrades, exit the current dock before running Setup. Keep your existing library and preferences.

- The dock, settings, library discovery, frame capture, updater and installer now run in Rust.
- The corner overlay stays on through application changes and videos. It measures supported application presents or Windows desktop composition, with no display refresh-rate substitution. Turn on detailed capture in Games if Windows needs permission. Exclusive fullscreen may obscure the overlay.
- Move the dock without moving Settings. The three Appearance previews share a fixed layout.
- Import signed theme files from Appearance. Standard remains included.

أغلق الشريط قبل تشغيل المثبّت يدويًا. انتقلت الإعدادات والمكتبة والعدّاد والمثبّت إلى Rust. تظل النافذة ثابتة عند نقل الشريط، وتبقى أزرار المظاهر في مكانها. يعرض العدّاد إطارات التطبيق عند توفرها أو إطارات سطح المكتب، ويظل مفعّلًا أثناء الفيديو. للقياس المباشر افتح الألعاب واختر تفعيل القياس المفصل للجلسة.

The installer is unsigned. SHA256SUMS.txt contains the file digests.
