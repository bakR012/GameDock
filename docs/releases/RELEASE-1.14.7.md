# GameDock 1.14.7

> **Unsigned Windows build.** GameDock and its installer have no Authenticode publisher signature. Windows may show an unknown publisher. The GitHub attestation identifies the build workflow and source commit. Verify the download using the steps below.
>
> **تنبيه لمستخدمي ويندوز** — التطبيق والمثبّت غير موقّعين بشهادة ناشر، وقد يظهر تنبيه «ناشر غير معروف». يتيح إثبات GitHub التحقق من مصدر البناء. خطوات التحقق موضّحة أدناه.

## Performance overlay

- Open **General → Performance** to preview the overlay. The preview uses sample values. The overlay starts off on new installations and remembers your choice on upgrades.
- Choose a top corner, a translucent or black background, or text only. Display FPS alone or combine it with CPU, GPU, GPU temperature, VRAM and RAM. Available readings depend on the graphics driver and game. A missing frame rate no longer falls back to monitor refresh or desktop activity.
- Changing the overlay updates it directly. Turning it off stops sampling. Regular use needs no administrator prompt. The separate **Allow once** option can grant other apps on your Windows account performance tracing access too. See the [permission details](https://github.com/bakR012/GameDock/blob/v1.14.7/README.md#performance-overlay).
- **Games → Minecraft** adds an optional F11 shortcut for Java Edition. Start in a window with the overlay on, then press F11 to fill the screen without borders. Press again to restore. Exclusive fullscreen can still hide external overlays.
- Updated Rust dependencies and added scheduled dependency checks.

## شريط الأداء

- افتح **الأداء** من **عام** لمعاينة الشريط بأرقام توضيحية. يبدأ الشريط مطفأً عند التثبيت الأول ويحتفظ باختيارك عند التحديث.
- اختر الزاوية العلوية والخلفية شبه الشفافة أو السوداء أو اعرض النص وحده. يمكنك عرض الإطارات فقط أو إضافة استهلاك المعالج وبطاقة الرسوميات وحرارتها وذاكرة الفيديو وذاكرة الجهاز. يعتمد توفر القراءات على اللعبة والتعريف، ولا يعرض العدّاد تردد الشاشة أو نشاط سطح المكتب عند غياب قياس الإطارات.
- تظهر تغييرات الشريط مباشرة ويتوقف القياس عند إطفائه. الاستخدام العادي لا يتطلب إذن مسؤول. زر **السماح مرة واحدة** اختياري ويتيح لتطبيقات أخرى على حساب ويندوز تتبّع الأداء أيضاً.
- من **الألعاب** افتح **Minecraft** لتفعيل اختصار F11 الاختياري لإصدار جافا. ابدأ اللعب في نافذة مع تشغيل الشريط. اضغط F11 لملء الشاشة بلا حدود، واضغطه مجدداً للرجوع. قد يحجب ملء الشاشة الحصري الشريط.
- حدّثنا مكتبات Rust وأضفنا فحصاً دورياً لها.

## Verify your download · التحقق من التنزيل

Download `GameDock-Setup-1.14.7.exe` and `SHA256SUMS.txt` from this release. Compare the first command's hash with the installer line. Use GitHub CLI for the second command. Stop if verification fails.

نزّل المثبّت وملف البصمات من هذا الإصدار وقارن ناتج الأمر الأول ببصمة المثبّت في الملف. يتحقّق الأمر الثاني من مصدر البناء باستخدام GitHub CLI. لا تشغّل الملف إذا فشل التحقق.

```powershell
Get-FileHash -Algorithm SHA256 .\GameDock-Setup-1.14.7.exe
gh attestation verify .\GameDock-Setup-1.14.7.exe -R bakR012/GameDock --signer-workflow bakR012/GameDock/.github/workflows/release.yml
```
