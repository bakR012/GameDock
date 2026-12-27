# Contributing to GameDock

Bug reports and suggestions are welcome in English or Arabic. [Open an issue](https://github.com/bakR012/GameDock/issues/new/choose) with a short example. For a security concern, follow [the private reporting instructions](SECURITY.md).

## Before opening a pull request

1. [Build a preview](../docs/build.md) on Windows x64. Keep each change focused on a single behaviour.
2. For UI changes, check English and Arabic, keyboard navigation, Windows scaling and both dock orientations. Use sample data in screenshots.
3. For performance changes, include the measurement conditions and a baseline. Separate private memory from total working set.
4. Describe what changed, what you ran and any untested hardware. Keep credentials, receipts, private theme packages and generated installers out of commits.

Run these from the repository root in a Visual Studio developer shell with PowerShell 7.

```powershell
cargo fmt --manifest-path native/Cargo.toml --check
cargo test --manifest-path native/Cargo.toml --locked --release
pwsh -File tools/Build.ps1 -Preview
```

## المساهمة

يمكنك الكتابة بالعربية. اشرح الخطوات والنتيجة المتوقعة وما حدث، واحذف المسارات الشخصية وأي رموز من الصور. عند تعديل الواجهة اختبر اللغتين واتجاه الشريط وتكبير ويندوز.
