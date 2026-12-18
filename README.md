# mewdo

A small Windows desktop planner for work, study and creative projects. Keep a task in sight and tick off individual steps as you go. A row of eight boxes with five checked shows 63% progress, even before you give the steps names.

<p align="center">
  <img src="docs/screenshots/tasks.png" width="46%" alt="Green widget with task progress and named steps">
  <img src="docs/screenshots/notes.png" width="46%" alt="Purple notes tab with the reading cat">
</p>

## Install on Windows x64

1. Open [Releases](https://github.com/vrodekisel/to-do-widget/releases) and download the Windows setup executable from **Assets**.
2. Run the installer for your Windows account. If Microsoft Edge WebView2 is missing, the installer needs internet access to fetch it.
3. Launch **mewdo**. Use the gear button to choose English or Russian, select a theme and configure reminders.

## Using the widget

- **Tasks** start with a single checkbox. Use the pencil to add a deadline, create steps or label them. Sort by deadline or newest first.
- **Daily** keeps a reusable list. Pick the local time when checkmarks reset each day.
- **Events** can include a description, date, start time and a reminder 15, 30 or 60 minutes beforehand.
- **Notes** hold independent pieces of text you can edit in place.

Drag the top bar to move the widget. Use **view** to switch to the full window. Closing the window keeps mewdo in the system tray. Right-click the tray icon to reopen the widget or quit.

Notifications are opt-in. Keep mewdo running at reminder time, including in the tray. Reminders missed while the computer is asleep or the app is closed are skipped.

## Local data

mewdo saves your planner in SQLite under `%LOCALAPPDATA%\com.todo-widget.desktop`. To back up your planner and widget placement, quit mewdo from the tray and copy this folder. Each Windows account has its own data.

## Development

Built with Tauri 2, Rust, React, TypeScript and SQLite. Install Node.js with npm and follow the [Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/) for Rust MSVC, C++ Build Tools and WebView2.

```powershell
npm ci
npm run tauri dev
```

Run the planner tests and build a Windows installer from the repository root.

```powershell
cargo test --locked --manifest-path src-tauri/Cargo.toml --lib
npm run tauri build -- --bundles nsis
```

The installer is written to `src-tauri/target/release/bundle/nsis/`.

## License

mewdo is available under the [MIT License](LICENSE). Fredoka and Nunito are distributed under the [Fredoka](public/fredoka-OFL.txt) and [Nunito](public/nunito-OFL.txt) SIL Open Font Licenses. See [third-party notices](public/THIRD-PARTY-NOTICES.txt) for bundled interface libraries.
