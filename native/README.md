# GameDock native 1.14.0 alpha

This Win32 prototype runs separately from the 1.13 installer. It uses Rust, windows-sys and event-driven GDI. The message loop blocks between Windows events. A timer is used only in measurement mode.

- The prototype reads local pinned links, the existing folder.txt and Steam manifests. It displays up to 12 icons at once. Use the mouse wheel to change pages. Click an icon to open the game. Steam titles currently share the Steam icon.
- Left-click ⋯ or the tray icon for a single settings window. Right-click for Restart or Exit. Game mode follows supported foreground games on the dock display. Its switch is session-only. The prototype reads language and game mode preferences without writing them.
- Build with `cargo build --locked --release`. Copy GameDock-White.ico next to the executable. Use `cargo test --locked` and `cargo clippy --locked --all-targets -- -D warnings`. In an empty working directory, `gamedock-native.exe --bench` renders 12 sample icons offscreen, opens settings and hides the dock over 60 seconds. The CSV records one sample per second and will not overwrite an existing file. This mode never launches games.
- The prototype lacks full launcher integration, per-game Steam artwork, live folder watching, multiple docks, customisation, paid skins, FPS service and update parity. It must not be distributed as a replacement for 1.13. Validate real gameplay, focus transitions, device scaling, accessibility and migration on a clean Windows account before promotion.
