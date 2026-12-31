# Privacy policy

**1 January 2027 · GameDock for Windows**

With FPS enabled and a compatible FrameView runtime present, GameDock can prepare a separate local monitor. When other readings are missing for a detected game it requests average frame rates, filters by the game process, and keeps the result in memory. No gameplay recording or benchmark file is created.

عند تفعيل الإطارات ووجود FrameView متوافق، يجهّز التطبيق أداة قياس محلية منفصلة. عند غياب القراءات الأخرى للعبة مكتشفة، تطلب الأداة متوسط الإطارات وتختار قراءة عملية اللعبة. تبقى النتيجة في الذاكرة دون تسجيل اللعب أو إنشاء ملف قياس.

Local discovery checks Heroic and Legendary installation records. When FPS is enabled, the optional RTSS fallback reads process identifiers and frame timing counters from an existing local statistics feed. The last detected game reading and its source are held in memory for this session. No RTSS profiles, process names or command lines are read from that feed.

يفحص التطبيق سجلات التثبيت المحلية في Heroic وLegendary. عند تفعيل الإطارات، يمكنه قراءة معرّفات العمليات وعدّادات الإطارات من إحصاءات RTSS المحلية إذا توفّرت. تبقى آخر قراءة للعبة ومصدرها في الذاكرة خلال الجلسة.

GameDock keeps settings, game paths, shortcuts and cached icons on your Windows profile. Your game selections, League companion paths, dock position, brightness settings and display identifiers also stay on this PC. The launcher does not upload your game library to the activation service. Frame and sensor samples stay in memory locally during normal operation and are never sent to the activation service.

- **Optional connections.** Update checks contact GitHub. Automatic icon lookup can send a missing game's name to Steam and fetch artwork from Steam servers. You can disable automatic checks in About and automatic icon downloads in Library. These services receive network data such as your IP address. Purchases open itch.io, which handles checkout under its own privacy policy.
- **Theme activation.** Redeeming a key sends the key, a public device key and a flag indicating permanently owned themes to the licensing service. It stores a key digest, device identifier derived from the public key, package, activation period and licence status to enforce device limits and validate access. It uses a time-based hash of the connecting IP to limit requests. Windows protects local receipts and imported theme data. Removing local data does not erase the server record or reset a redeemed key.
- **Questions and requests.** Contact the maintainer via the [project issue tracker](https://github.com/bakR012/GameDock/issues) to request a private contact channel for access or deletion requests. Issues are public. Never post activation codes, receipts or identifying information there.

### سياسة الخصوصية

يحفظ GameDock الإعدادات ومسارات الألعاب والاختصارات والأيقونات على حساب ويندوز. تبقى اختيارات الألعاب ومسارات التطبيقات المرافقة للعبة League وموضع الشريط ومستويات السطوع ومعرّفات الشاشات على الجهاز. لا يرفع التطبيق مكتبة الألعاب إلى خدمة التفعيل. تبقى عينات الأداء في ذاكرة الجهاز أثناء الاستخدام العادي ولا تُرسل إلى خدمة التفعيل.

- يتصل فحص التحديثات بـ GitHub. قد يرسل البحث التلقائي عن الأيقونات اسم اللعبة إلى Steam لتنزيل صورتها. يمكن إيقاف الميزتين من «عن التطبيق» و«المكتبة». تستقبل هذه الخدمات بيانات الاتصال مثل عنوان الإنترنت. تتم عملية الشراء على itch.io وفق سياسته.
- عند تفعيل مظهر، يرسل التطبيق الرمز ومفتاحاً عاماً للجهاز ومؤشراً للمظاهر المملوكة دائماً. تحفظ الخدمة بصمة الرمز ومعرّفاً مشتقاً من المفتاح العام والحزمة ومدة التفعيل وحالة الترخيص لتطبيق حدود الأجهزة والتحقق من الاستحقاق. تستخدم بصمة مرتبطة بالوقت لعنوان الإنترنت للحد من الطلبات. يحمي ويندوز بيانات الاستيراد والإيصالات المحلية. حذفها لا يمحو سجل الخادم ولا يعيد تهيئة الرمز.
- لطلبات الاطلاع أو الحذف، اطلب من المطوّر قناة تواصل خاصة عبر [صفحة المشروع](https://github.com/bakR012/GameDock/issues). الصفحة علنية، فلا تنشر رموزاً أو إيصالات أو بيانات شخصية.
