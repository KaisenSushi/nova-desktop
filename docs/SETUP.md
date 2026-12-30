# Nova as the desktop of Windows

`nova-desktop.exe --setup`, started by the user it is for, installs Nova and makes it the desktop from the next sign-in on. It asks nothing but the
question of Windows for an administrator, and not even that when it is started as one. It ends with:

| Code | Meaning |
|---|---|
| 0 | Done. It counts from the next sign-in on |
| 1 | Windows did not allow all of it. Everything was taken back |
| 2 | Another shell, such as Smooth Desktop, is set up. Turn it off with its own switch first |
| 3 | Not started by a user who is an administrator (also: started by Windows itself) |
| 4 | The question of Windows was answered with no |
| 5 | Nova is already the desktop of another user of this computer |
| 6 | This Windows has no `ShellAppRuntime.exe`. Update Windows first |

In a version of Windows that comes with Nova, permanent mode is on by itself when its setup runs this once at the first sign-in of the user
(`FirstLogonCommands` of the answer file) and then restarts. Not from `SetupComplete.cmd`: that runs as Windows itself, before there is a user, and
ends with 3. Started by hand, as from a download, Nova leaves permanent mode off until it is switched on in the settings.

An update from the settings renews the program itself, but not the protected copies in `C:\Program Files\Nova Desktop`. To renew those too, run
`"%LOCALAPPDATA%\Programs\Nova Desktop\nova-desktop.exe" --setup` once more after an update, or switch Permanent mode off and on again.

## The ways back

- Hold left Shift and left Ctrl while signing in, until the desktop is there.
- Settings, General, Permanent mode.
- `C:\Program Files\Nova Desktop\rollback.bat`, also from a command prompt.
- By themselves: when the bar does not come up, is ended by hand, or crashes or hangs again and again, and when `nova-shell.exe` is gone or broken.

## For testers

Please on a computer that may be restarted, with your work saved. Note the version of Windows (`winver`) and what is in
`%LOCALAPPDATA%\Nova Desktop\shell.log`.

1. Turn on permanent mode, restart. Is the bar there, how long did it take, do the programs start that start with Windows?
2. Ctrl+Shift+Esc opens the Task Manager. Win, Win+E, Win+R, Win+D, Win+Shift+S, Alt+Tab, Win+V, Win+L work.
3. Settings, Windows Security, the Store, the Control Panel, `ncpa.cpl` and a printer open.
4. Lock, sleep, wake. Another resolution, another scaling (125%, 150%), a second screen on and off, a USB drive in and out.
5. Laptop: battery, Wi-Fi with a password, brightness, touchpad gestures, closing and opening the lid.
6. A game in full screen, with its anti-cheat. The bar is gone, Win opens Start, and the game goes on.
7. Write something in Notepad, choose Shut down, and cancel it. Is the bar still there after half a minute?
8. Task Manager: end `nova-shell.exe`. Explorer is there within half a minute, and also after signing in again.
9. Permanent mode on again. Rename `C:\Program Files\Nova Desktop\nova-shell.exe` and restart. Windows restarts once by itself and then has Explorer,
   and it does not restart again at the next sign-in.
10. Permanent mode on again. Restart with left Shift and left Ctrl held. Explorer is there.
11. Permanent mode on again. Uninstall Nova in Installed apps. Explorer is there, and nothing of Nova is left after a restart.
12. If you can: all of this once with UAC off, and once on a computer with a second user.
