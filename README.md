# GameDock

[Download GameDock for Windows x64](https://github.com/bakR012/GameDock/releases/latest) · [الإصدارات](https://github.com/bakR012/GameDock/releases)

GameDock is a native Rust game launcher for Windows. It discovers games, watches library folders for changes, and keeps manual shortcuts alongside detected games. Drag an icon to reorder it. Scroll the dock to see more games. Left-click the tray icon or dock menu button to open Settings. Right-click for Restart and Exit.

شريط ألعاب عربي وإنجليزي لويندوز. اسحب الاختصارات إلى الشريط لإضافتها وحرّك الأيقونات لترتيبها. اضغط على زر الشريط أو أيقونته بجانب الساعة لفتح الإعدادات، وبالزر الأيمن لإعادة التشغيل أو الخروج. عند التحديث اليدوي، أغلق GameDock ثم شغّل المثبّت الجديد. تبقى إعداداتك ومكتبتك على الجهاز.

**Reinstalling 1.14.1**

The original 1.14.1 installer was withdrawn. If you already installed it, exit GameDock, download the replacement installer from [the release page](https://github.com/bakR012/GameDock/releases/tag/v1.14.1) and run it without uninstalling. The in-app updater accepts only higher version numbers.

إذا كنت تستخدم 1.14.1، أغلق GameDock وشغّل المثبّت البديل من [صفحة الإصدار](https://github.com/bakR012/GameDock/releases/tag/v1.14.1) فوق نسختك الحالية. لا تحتاج لإلغاء التثبيت.

## Settings

- **General** controls startup, monitor selection, dock position and settings access. Settings stays where you put it.
- **Library** scans supported launchers and lets you choose a shortcut folder or pin individual games.
- **Games** controls Game Mode, the FPS overlay and the Minecraft launcher.
- **Appearance** keeps the preview controls in place. Select Standard to adjust the dock colour and the number of visible icons. To add a theme, extract its ZIP, choose **Import theme** and select the .gdtheme file. Keep the download for reinstalls.
- **About** checks GitHub for stable updates. You can disable automatic checks. Setup verifies the initial app launch and restores the previous files if startup fails.

## FPS

Use **Games → FPS counter** to show a small number in either top corner. The overlay stays enabled during video playback. On supported foreground applications the optional session capture measures successful DXGI and Direct3D 9 presents per swap chain. If Windows requires permission, select **Set up counter**. Only the separate capture process requests elevation. It ends when the counter is switched off or GameDock exits.

When no supported stream is available, the number measures Windows desktop composition. An idle desktop may record very few frames. A dash indicates there is no valid sample yet. Submitted frames, desktop composition and frames seen on screen can differ. Exclusive or protected surfaces can obscure external overlays.

فعّل العدّاد من **الألعاب** واختر الزاوية. للقياس المباشر في التطبيقات المدعومة استخدم **إعداد العداد** إذا طلب ويندوز إذنًا. عند غياب بيانات التطبيق يعرض العدّاد إطارات سطح المكتب، وقد ينخفض الرقم عند سكون الصورة. تعني الشرطة أن القياس غير متاح بعد. قد تحجب بعض الألعاب العدّاد في وضع ملء الشاشة الحصري.

## Build

Use Windows x64, current stable Rust with MSVC, the Windows SDK, Visual Studio C++ build tools and PowerShell 7. Run `pwsh -File tools/Build.ps1`. The build uses Cargo.lock, runs unit and Windows integration checks and creates the installer, source archive and SHA-256 checksums in dist/1.14.1.

The application is GPL-3.0-only. Optional third-party theme data is distributed separately. The installer is unsigned. Compare its SHA-256 with the release manifest before opening it.
