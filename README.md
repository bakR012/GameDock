# GameDock

[Download GameDock for Windows x64](https://github.com/bakR012/GameDock/releases/latest) · [الإصدارات](https://github.com/bakR012/GameDock/releases)

GameDock is a native Rust game launcher for Windows. It discovers games, watches library folders for changes, and keeps manual shortcuts alongside detected games. Drag an icon to reorder it. Scroll the dock to see more games. Left-click the tray icon or dock menu button to open Settings. Right-click for Restart and Exit.

شريط ألعاب عربي وإنجليزي لويندوز. اسحب الاختصارات إلى الشريط لإضافتها وحرّك الأيقونات لترتيبها. اضغط على زر الشريط أو أيقونته بجانب الساعة لفتح الإعدادات، وبالزر الأيمن لإعادة التشغيل أو الخروج. عند التحديث اليدوي، أغلق GameDock ثم شغّل المثبّت الجديد. تبقى إعداداتك ومكتبتك على الجهاز.

## GameDock 1.14.6

- An owned theme shows **Apply** until you select it, then **Active**. Both states hide **Activate key** and **Import**.
- To redeem a key or import a theme file, open **Appearance → Theme store → All themes** and select a theme you don't own. Both actions return to that preview if access expires.

- يظهر زر **تطبيق** للمظهر الذي تملكه، وبعد اختياره تظهر علامة **مفعّل**. يختفي زرا **تفعيل مفتاح** و**استيراد** في الحالتين.
- لتفعيل مفتاح أو استيراد ملف، افتح **المظهر ← متجر المظاهر ← كل المظاهر** واختر مظهراً لا تملكه. يعود الزرّان إلى معاينته إذا انتهت صلاحية الترخيص.

## GameDock 1.14.5

### Appearance and themes

- Open **Appearance → Theme store** to browse previews and prices. Select **Owned** to see your themes, then choose a card and press **Apply**. The price button opens the theme’s itch.io page.
- Adjust the entire dock size and the number of visible icons independently. **Classic** preserves the original size. The controls follow your Windows accent.
- The store and back buttons share the same position. Previews return to your filtered list, and their rounded corners blend into the card on hover.
- The active theme keeps the preview and controls in place. The activation window uses the dark GameDock design in English and Arabic.
- AquaDrift distinguishes ocean and river habitats by colour. **More options** controls school size, motion and bubbles. Pixel Forge has new metallic slot details and no translucent border around the dock.

### المظهر والمتجر

- افتح **المظهر ← متجر المظاهر** لمعاينة الثيمات والأسعار. اختر «مظاهري» لعرض ما تملكه واضغط على بطاقة المظهر ثم «تطبيق». يفتح زر السعر صفحة الشراء على itch.io.
- اضبط حجم الشريط وعدد الأيقونات بشكل مستقل. يحافظ خيار «عادي» على الحجم الأصلي، وتتبع أدوات التحكم لون ويندوز.
- يبقى زر المتجر وزر الرجوع في نفس المكان. تعود من المعاينة إلى القائمة التي اخترتها، وتنسجم حواف الصور مع لون البطاقة عند تمرير الماوس.
- تظل المعاينة ثابتة ويختفي زرا التفعيل والاستيراد من المظهر النشط. نافذة التفعيل داكنة بالعربية والإنجليزية.
- يتميّز المحيط والنهر في AquaDrift بألوان مختلفة، وتجمع «خيارات إضافية» حجم السرب والحركة والفقاعات. حصل Pixel Forge على تفاصيل معدنية جديدة وأزلنا الإطار الشفاف المحيط بالشريط.

## GameDock 1.14.4

The dock stays out of the Windows taskbar and Alt+Tab on every display, even if you enabled the old Alt+Tab option. That switch has been removed. Open Settings from the dock menu or the optional system tray icon.

يبقى الدوك مخفياً من شريط مهام ويندوز وAlt+Tab على كل الشاشات، حتى لو فعّلت خيار الظهور سابقاً. أزلنا هذا الخيار. يظل بإمكانك فتح الإعدادات من قائمة الدوك أو الأيقونة الاختيارية بجانب الساعة.

## GameDock 1.14.3

Open **Appearance → Theme store → All themes → unowned theme → Activate key** to redeem a theme on this Windows profile. You only need an internet connection to activate. GameDock sends the key, a public device key and a mask of permanently owned themes to the activation service. A time-limited key starts on first redemption. Preserve your Windows profile. A new PC or a profile reset may require another activation. Existing theme imports stay available.

من **المظهر ← متجر المظاهر ← كل المظاهر ← مظهر لا تملكه ← تفعيل مفتاح** ألصق المفتاح على حساب ويندوز الذي ستستخدمه. يلزم الإنترنت وقت التفعيل فقط. تبدأ المدة من أول تفعيل، وقد تحتاج إلى تفعيل آخر عند تغيير الجهاز أو إعادة ضبط الحساب. تبقى المظاهر المستوردة سابقاً متاحة.

## GameDock 1.14.2

Settings now renders rounded edges and text at your monitor's resolution. Use **About → Check for new updates** to update from either build of 1.14.1.

يُحسّن 1.14.2 وضوح النص واستدارة زوايا الإعدادات. يمكنك التحديث من الإصدار السابق عبر **عن التطبيق ← التحقق من وجود تحديثات**.

## Settings

- **General** controls startup, monitor selection, dock position and settings access. Settings stays where you put it.
- **Library** scans supported launchers and lets you choose a shortcut folder or pin individual games.
- **Games** controls Game Mode, the FPS overlay and the Minecraft launcher.
- **Appearance** keeps the preview controls in place. Select Standard to adjust the dock colour. To add a theme, extract its ZIP, open the matching unowned theme in **Theme store**, choose **Import** and select the .gdtheme file. Keep the download for reinstalls.
- **About** checks GitHub for stable updates. You can disable automatic checks. Setup verifies the initial app launch and restores the previous files if startup fails.

## FPS

Use **Games → FPS counter** to show a small number in either top corner. The overlay stays enabled during video playback. On supported foreground applications the optional session capture measures successful DXGI and Direct3D 9 presents per swap chain. If Windows requires permission, select **Set up counter**. Only the separate capture process requests elevation. It ends when the counter is switched off or GameDock exits.

When no supported stream is available, the number measures Windows desktop composition. An idle desktop may record very few frames. A dash indicates there is no valid sample yet. Submitted frames, desktop composition and frames seen on screen can differ. Exclusive or protected surfaces can obscure external overlays.

فعّل العدّاد من **الألعاب** واختر الزاوية. للقياس المباشر في التطبيقات المدعومة استخدم **إعداد العداد** إذا طلب ويندوز إذنًا. عند غياب بيانات التطبيق يعرض العدّاد إطارات سطح المكتب، وقد ينخفض الرقم عند سكون الصورة. تعني الشرطة أن القياس غير متاح بعد. قد تحجب بعض الألعاب العدّاد في وضع ملء الشاشة الحصري.

## Build

Use Windows x64, current stable Rust with MSVC, the Windows SDK, Visual Studio C++ build tools and PowerShell 7. Run `pwsh -File tools/Build.ps1`. The build uses Cargo.lock, runs unit and Windows integration checks and creates the installer, source archive and SHA-256 checksums in dist/1.14.6.

The application is GPL-3.0-only. Optional third-party theme data is distributed separately. The installer is unsigned. Compare its SHA-256 with the release manifest before opening it.
