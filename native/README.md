# GameDock for Windows 1.14.0

GameDock.exe is a Rust Win32 application. The standard dock uses a layered GDI surface and waits for input, foreground changes and directory notifications. The optional corner counter runs in its own click-through window. Game detection uses local installation records and known renderers. ETW measures presents from supported games. Outside games the display reports configured refresh in Hz. Exclusive fullscreen and browser accessibility limitations still apply.

GameDock.Desktop.exe reads the existing library and settings and sends an in-memory snapshot with 32-pixel icons. It also opens the settings editor, handles contextual commands and supports custom themes, multi-display layouts, libraries above 256 entries and Alt+Tab integration. Those layouts retain the desktop helper. The optional frame service or a capture worker adds memory while measuring a game.

## Build and test

Use Windows x64, a current stable Rust MSVC toolchain, Windows SDK, .NET Framework and PowerShell 7. Build both executables and the installer with GameDock/Build-Release.cmd. Run tools/Stage-Release.ps1 -Replay with Node 24 for a clean distribution check. Run cargo test --locked and cargo clippy --locked --all-targets -- -D warnings inside native.

## Measurement

Run GameDock.exe --bench from an empty working directory for 12 synthetic entries or --bench-local for a snapshot of your own library. The 60-second offscreen test measures the Rust process after discovery. It includes a standard bar, synthetic counter redraws and a hidden bar for 20 seconds each. The CSV separates resident private bytes, private commit and total working set. It excludes helper processes, service memory and actual gameplay. Use a real game to check frame accuracy, exclusive fullscreen support and frame-time impact.
