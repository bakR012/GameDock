# GameDock 1.16.1

- FPS responds faster to frame cap changes and drops old readings when you switch windows. GameDock checks Windows counters, graphics events and any running RTSS feed.
- If those sources have no reading for a detected game, the optional background monitor can use an already installed NVIDIA FrameView runtime. No extra tray icon or separate checker is needed. FrameView reports an average that may take several seconds to settle.
- If the counter stays blank, use **General → Performance → Set up** for Windows frame events. Some games require Borderless mode. GameDock does not change Windows permissions automatically.
- When Windows cannot send an enabled update alert and the tray icon is unavailable, a short notice can appear beside the dock outside games. Clicking it opens **About**.

Unsigned Windows build. SHA-256 checksums and GitHub build provenance are included.

## العربية

- يستجيب عدّاد الإطارات أسرع لتغيّر حد الإطارات ويتجاهل القراءات القديمة عند تبديل النوافذ. يستفيد من عدّادات ويندوز وأحداث الرسوميات وقراءات RTSS المتاحة.
- إذا غابت القراءة للعبة مكتشفة، يمكن استخدام NVIDIA FrameView المثبّت مسبقاً عبر أداة خلفية بلا أيقونة إضافية. لا تحتاج إلى تشغيل أداة فحص منفصلة. قد يستغرق استقرار متوسط FrameView عدة ثوانٍ.
- إذا بقي مكان الإطارات فارغاً، افتح «عام ← الأداء ← إعداد الإذن». قد تحتاج بعض الألعاب إلى وضع النافذة بلا حدود. لا يغيّر التطبيق صلاحيات ويندوز تلقائياً.
- يظهر تنبيه قصير بجوار الشريط خارج اللعب عند تعذّر إرسال إشعار التحديث المفعّل وغياب أيقونة منطقة الإعلام. الضغط عليه يفتح «عن التطبيق».

المثبّت غير موقّع بشهادة ناشر ويندوز. تتوفر بصمات الملفات وإثبات البناء من GitHub.
