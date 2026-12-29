## Windows setup

- Setup and GameDock now include the Visual C++ runtime they need. A separate redistributable is no longer required.
- Silent setup accepts `--silent`, `/S`, `/quiet` and `/silent`. Invalid combinations with a quiet flag exit with an error without opening a dialog.

## التثبيت على ويندوز

- أصبح المثبت والتطبيق يتضمنان مكتبة تشغيل Visual C++ المطلوبة، فلا تحتاج إلى تثبيتها بشكل منفصل.
- يدعم المثبت خيارات إضافية للتثبيت الصامت ويعيد رمز خطأ دون فتح نافذة عند تمرير خيارات صامتة غير صالحة.

**Unsigned Windows build** · Windows x64. Windows may show an unknown publisher. Compare the installer with `SHA256SUMS.txt` and verify its GitHub build provenance with `gh attestation verify GameDock-Setup-1.15.3.exe --repo bakR012/GameDock`.

المثبّت غير موقّع بشهادة ناشر ويندوز. تحقّق من البصمة وإثبات البناء قبل التشغيل.
