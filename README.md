# Nova Desktop

A black and white desktop for Windows 11: the taskbar, Start, search, the file explorer and quick settings, in one program of a few megabytes.
It asks for no account and has no tracking. Which apps were open, and where, is remembered on your PC only, and Settings, General switches that off. Only what you switch on goes online: weather, calendars, public contributions from GitHub.

![Start, in black](docs/images/start.png)

| | |
|---|---|
| ![Search](docs/images/search.png) | ![Settings](docs/images/settings.png) |
| ![Quick settings](docs/images/quick.png) | ![Start, in white](docs/images/start-white.png) |

## Installing

1. Download `nova-desktop.exe` from the [newest release](https://github.com/KaisenSushi/nova-desktop/releases/latest). To try it, just start it: the bar
   takes the place of the taskbar until you quit. Right-click it for the settings.
2. To install it, open a terminal in that folder and run `.\nova-desktop.exe --install`: that copies it to your programs, with a shortcut and an entry
   in *Installed apps*. *Start with Windows* is in Settings, General.

Windows may say that it does not know the program, because it is not signed. *More info*, *Run anyway* starts it. The SHA-256 of the file stands beside it
on the release page.

Needs Windows 11, 64 bit.

**To go back:** Settings, About, Quit brings the Windows taskbar back at once. If you installed it, remove
Nova in *Installed apps*; otherwise switch off *Start with Windows* and delete the file.
Nova can also be the desktop in place of Explorer: see [docs/SETUP.md](docs/SETUP.md), also for the ways back from there.

## What is in it

- **Bar:** pinned icons, Start and apps, clock and status, in three blocks that anything can be dragged between. With a maximised window they join into one.
- **Start and search:** apps, files, every page of the Windows settings, sums and commands. It learns what you open, on this computer only.
- **File explorer:** tabs, a Home page, previews, and the layout you know from Windows 11.
- **Snipping tool:** an area, a window or the screen, with a pen, a marker, arrows, boxes and blur.
- **Also:** app groups, a gaming mode, window previews, Alt+Tab as a grid or as cards, clipboard history, volume, media, tray icons.
- **Apps from last time and workspaces:** after signing in Nova offers to open your apps again with their windows in their places; a saved set of
  apps opens with Win+Alt+1 to 9.
- **Looks:** black or white, as frosted glass, liquid glass or solid, in any colour. App icons as they are, or as one matching set.
  Animations calm, jumpy or none.
- **Updates:** only when you press *Check for updates*. The file is checked before it is used, and the old version comes back if the new one does not start.

It installs no driver and never touches games: in a full-screen game it hides and rests. Two things reach further, and only when you turn them on in
Settings, Appearance: the dark look of old windows of Windows, such as the Control Panel, loads a small library into those tools of Windows; and the
corners of all apps change a file of Windows, with a copy kept to go back.

## Building

[Rust](https://rustup.rs) and the Visual Studio C++ build tools are all that is needed.

```
cargo build -p nova-dark --profile fast        the dark look for old windows of Windows; first, as it goes into the program
cargo build -p smooth-shell --profile fast     builds quickly, runs like the release
target\fast\nova-desktop.exe --try            beside the taskbar, no keys taken
target\fast\nova-desktop.exe --quit           ends it
```

The crates keep their names from Smooth Desktop, so that changes there stay easy to take over. See [docs/DESIGN.md](docs/DESIGN.md) for how it works and
[CONTRIBUTING.md](CONTRIBUTING.md) for how to change it.

## Licence and thanks

GPL-3.0, see [LICENSE](LICENSE). Nova Desktop is a changed version of [Smooth Desktop](https://github.com/laroping/smooth-desktop) 1.0.5, changed since
30 December 2026. It is an independent project, not affiliated with or endorsed by Smooth Desktop, Smooth, WinRust or Microsoft.

- Smooth Desktop is a changed version of [Smooth](https://github.com/fursonek/smooth) (GPL-3.0).
- The file explorer, what it is built on and `crates/shell/src/start.rs` come from [WinRust](https://github.com/HuhDept/WinRust), (c) 2026 Lemxy, MIT or Apache-2.0 ([licenses/winrust](licenses/winrust)), and are changed as well.
- `motion`, `shapes` and `compose` are under MIT or Apache-2.0, as in Smooth Desktop.
- The corners of all apps are the work of [dwm-radius](https://github.com/nohuto/dwm-radius) by nohuto, which is fetched when you ask for it.
- All libraries with their licences: [licenses/THIRD-PARTY.txt](licenses/THIRD-PARTY.txt).
- Weather data by [Open-Meteo](https://open-meteo.com), CC BY 4.0. Windows and its logo are trademarks of Microsoft.
