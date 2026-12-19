# GameDock shop · local draft

## مسودات المنتجات

| المنتج | السعر بالدولار | ما يحصل عليه المشتري |
| --- | ---: | --- |
| AquaDrift | 1.99 | حوض بحري ونهري مع 16 نوعًا من الأسماك وثلاثة ألوان لكل بيئة وخيارات للحركة والكثافة والفقاعات |
| Pixel Forge | 0.99 | إطارات بكسل بثلاث خامات وثلاثة ألوان للتحديد |

الدفعة مرة واحدة لكل مظهر. يبقى GameDock العادي مجانيًا. لا توجد صفحة بيع أو حساب بائع مربوط بهذه النسخة. الأوصاف بالعربية والإنجليزية في [catalog.json](catalog.json). صور الكتالوج في [Catalog](../GameDock/Catalog) للمعاينة فقط.

## اختيار مزوّد الدفع

الخيار المقترح للتجربة هو [itch.io](https://itch.io/docs/creators/payments) بالدفع المباشر عبر PayPal وحصة متجر مضبوطة على 0%. يمكن إدراج المظاهر كإضافات لأداة. اختبر قبول الحساب وسعر كل منتج وإمكانية السحب قبل اتخاذ القرار. يتحمل البائع مسؤولية الضرائب في وضع الدفع المباشر. قد يتطلب الربط حساب أعمال.

| صافي العملية بالدولار قبل الضرائب والصرف والسحب | AquaDrift | Pixel Forge |
| --- | ---: | ---: |
| Gumroad مباشر ببطاقة، 12.9% و0.80 دولار | 0.93 | 0.06 |
| itch.io بحصة 0% وPayPal دولي عادي، 4.4% و0.30 دولار | 1.60 | 0.65 |
| itch.io بحصة 0% وPayPal للسلع الرقمية الصغيرة، 5.5% و0.05 دولار عند الموافقة | 1.83 | 0.89 |

هذه تقديرات حسابية بالدولار. تختلف الرسوم بحسب البلد ونوع الحساب. يشترط [PayPal](https://www.paypal.com/kw/business/paypal-business-fees?locale.x=en_KW) قبول طلب تسعير الدفعات الصغيرة، ولا توجد موافقة لهذا المشروع حتى الآن. راجع رسوم السحب المنفصلة قبل تحويل مبالغ صغيرة.

لا يوجد ربط حيّ مع itch.io. عند اختباره، خصّص صفحة مستقلة لكل منتج واحتفظ بمفاتيح الخدمة في الخادم. تحقّق من [سجل المدفوعات](https://itch.io/docs/api/serverside) والمنتج والمبلغ والعملة وحالة الاسترداد قبل إصدار ترخيص موقّع. لا يكفي امتلاك رابط التنزيل أو إدخال بريد إلكتروني لإثبات الدفع. اختبر الاستعادة والإلغاء قبل تفعيل المتجر.

## تكامل Gumroad التجريبي السابق

يبقى هذا المزوّد معطّلًا. الخطوات أدناه توثّق كيفية اختبار التكامل الموجود إذا وقع الاختيار عليه مستقبلًا.

1. أنشئ حساب البائع وأدخل الهوية ووسيلة التحويل داخل [إعدادات الدفع](https://gumroad.com/settings/payments) مباشرة. راجع [شروط السحب](https://gumroad.com/help/article/13-getting-paid) وحدود التحويل لحسابك. لا تدخل بيانات البنك في السورس أو المحادثة.
2. أنشئ منتجين رقميين منفصلين بسعر ثابت بالدولار، ومفتاح ترخيص مستقل لكل منهما وفق [دليل المفاتيح](https://gumroad.com/help/article/76-license-keys). لا تضع ملفات المظاهر الأصلية في التنزيل العام. أضف وصف المنتج وصورة المعاينة وتعليمات إدخال المفتاح. راجع ملكية الرسومات والأيقونات قبل البيع.
3. السعر المقترح لـ Pixel Forge يترك هامشًا ضئيلًا. بافتراض رسوم بيع مباشر 10% و0.50 دولار ورسوم بطاقة 2.9% و0.30 دولار، يصبح الصافي التقديري 0.93 دولار للحوض و0.06 دولار للثيم الآخر قبل أي تكاليف أو ضرائب إضافية. راجع [الرسوم](https://gumroad.com/help/article/66-gumroads-fees) عند التفعيل. تختلف مبيعات Discover.
4. نفّذ [طلبًا تجريبيًا](https://gumroad.com/help/article/62-testing-a-purchase) في حساب البائع لكل مظهر. اختبر عنوان الإيصال والاستعادة والإلغاء والاسترجاع على بناء الاختبار. أبقِ الدفع معطّلًا إذا لم تستطع تمييز المبيعات الحقيقية عن التجريبية.
5. انشر وصف الخصوصية وسياسة الاسترداد وحد الجهازين وفترة العمل دون اتصال قبل فتح الشراء. السعر والدفع لا يتفعّلان بمجرد بناء التطبيق.

## Deployment notes for the operator

Run `tests/Test-Store.ps1` on Windows with Node 24 and .NET Framework. It generates disposable RSA keys in memory, checks two independent build modes, exercises the local HTTP handler with mocked provider replies and checks Windows DPAPI. Neither test mode submits an order.

The service listens only on 127.0.0.1 port 47821. Use one isolated host per environment. Set GD_MODE to sandbox or live. Point GD_PRIVATE_ROOT to a restricted directory outside the repository, public web root and cloud sync. In its matching mode subdirectory place a unique RSA-3072 PKCS#8 signing.pem with exponent 65537, Aquarium.png, pixel-forge.json, and confirmed-sales.json. Use different keys, products and sample packs for sandbox. Keep private keys in restricted server storage. The local preview assets are development inputs. No deployment key is bundled.

- Set GD_SELLER to the Gumroad seller ID, GD_AQUADRIFT and GD_FORGE to the matching product IDs. Run `node store/service.mjs`. It prints the public modulus for StoreConfig.cs. Never paste a private key or seller token into the client.
- Terminate HTTPS at a trusted reverse proxy, overwrite X-Real-IP, block direct access, enforce request limits and disable request body logging. Serve POST /v1/activate on the configured HTTPS hostname. Send customer keys only to the provider's license verification API. The API request disables incrementing the provider use count.
- Confirm the real receipt schema with the provider. The service requires one item, matching key, seller, product, currency and price, and rejects refunds, disputes, chargebacks, recurring purchases and test flags. When the test flag is absent, live mode requires a separately verified paid sale ID in confirmed-sales.json, an array initially set to []. Do not auto-populate it from unverified license replies. Sandbox requires an explicit test flag. Missing provider evidence blocks activation.
- A receipt is signed over the SKU, store identifiers, random installation ID, request nonce, issue and expiry times and pack digest. The local database holds digests for sale and installation identifiers with a seven-day expiry. The proposed limit is two installations per purchase. Reuse a slot by letting it expire. The app keeps a user-protected Windows receipt, attempts renewal after one day and falls back to Standard when access expires. A provider rejection during renewal removes the local grant. Only the user's purchased pack is delivered. A licensed user can still copy data available on their machine.
- Enter the public identifiers, separate product links and HTTPS endpoint in the matching branch of [StoreConfig.cs](../GameDock/StoreConfig.cs). Build the test client with `GameDock\Build-Release.cmd sandbox`. Do not ship the sandbox executable. Test correct and wrong products, replay, offline expiry, disabled keys, refunds, both slots and recovery on a new installation. Repeat the release checks after setting the live branch. Never commit receipts, databases, seller credentials or raw packs.
