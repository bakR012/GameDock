# GameDock 1.14.0

## العربية

- يشغّل Rust الشريط العادي ونافذة العدّاد. تفتح إعدادات Windows وقارئ مكتبة الألعاب عند الحاجة. تحتفظ بعض التخطيطات المخصصة بواجهة سطح المكتب للتوافق.
- يعرض العدّاد معدل الإطارات المقاس عند اكتشاف لعبة مدعومة. خارج الألعاب يظهر تردد الشاشة مع Hz. تعني الشرطة أن القياس غير متاح بعد. قد يتطلب قياس اللعبة إعداد العدّاد مرة واحدة من «الألعاب».
- يتعامل العدّاد مع تبديل التطبيقات وتغيير الشاشات وإعادة ترتيب النوافذ. يعتمد إخفاء الفيديو على ملء الشاشة واسم المشغّل أو عناصر تحكم الفيديو المتاحة في المتصفح. قد تحجب بعض الألعاب الحصرية أي طبقة عرض خارجية.
- حدّث من «عن التطبيق» أو أغلق GameDock وشغّل المثبّت. أبقِ ملفي التطبيق معًا. البيع ما زال معطّلًا.

## English

- Rust runs the standard Windows dock and independent counter. The desktop helper handles settings, library discovery and compatibility layouts.
- Supported games show measured FPS. Outside games the labelled Hz value is the configured refresh rate of the active screen. A dash means there is no valid game reading yet. Windows may need one-time counter setup under Games.
- The counter survives foreground transitions and checks the active monitor and window order. Fullscreen media detection uses player identity or accessible browser controls. Some exclusive fullscreen titles can block external overlays.
- Update via About or exit GameDock and run the installer. Keep both executables together. Checkout remains disabled.
