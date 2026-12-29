# Security policy

Use the [latest stable Windows build](https://github.com/bakR012/GameDock/releases/latest) when checking a report. Include your exact version if you cannot update.

## Reporting a concern

Check the [Security tab](https://github.com/bakR012/GameDock/security) for **Report a vulnerability**. If unavailable, [request a private contact channel](https://github.com/bakR012/GameDock/issues/new) using only a generic subject. Wait for the maintainer to arrange private contact before sending details.

Keep reproduction steps, personal files, receipts and activation keys out of public issues. In private, describe the affected version, Windows build, observed behaviour and impact. Redact account names and local paths.

## Verify a download

GameDock 1.15.4 ships without an Authenticode publisher certificate. The release workflow verifies GitHub build attestations before publishing. From the download folder, compare the hexadecimal hash with the installer entry in [SHA256SUMS.txt](https://github.com/bakR012/GameDock/releases/download/v1.15.4/SHA256SUMS.txt).

```powershell
Get-FileHash .\GameDock-Setup-1.15.4.exe -Algorithm SHA256
```

To check provenance with GitHub CLI, run the following command.

```powershell
gh attestation verify .\GameDock-Setup-1.15.4.exe -R bakR012/GameDock
```

If the checksum differs or verification fails, stop and check the [release page](https://github.com/bakR012/GameDock/releases/tag/v1.15.4). Keep your security software enabled.

## العربية

المثبّت بلا شهادة ناشر ويندوز. استخدم أمر الفحص الأول في مجلد التنزيل وقارن البصمة بسطر المثبّت في ملف [البصمات](https://github.com/bakR012/GameDock/releases/download/v1.15.4/SHA256SUMS.txt). يتحقق الأمر الثاني من إثبات البناء باستخدام GitHub CLI. إذا اختلفت النتيجة فلا تشغّل الملف.

للإبلاغ عن مشكلة أمنية استخدم خيار الإبلاغ الخاص إن ظهر في [صفحة الأمان](https://github.com/bakR012/GameDock/security). إن غاب، اطلب قناة تواصل خاصة بعنوان عام من دون نشر تفاصيل المشكلة أو أي بيانات شخصية.
