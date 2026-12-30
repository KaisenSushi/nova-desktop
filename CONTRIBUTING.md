# Changing Nova Desktop

Start with [docs/DESIGN.md](docs/DESIGN.md); it is short and says which rules must hold.

## Building

[Rust](https://rustup.rs) and the Visual Studio C++ build tools are all that is needed.

```
cargo build -p nova-dark --profile fast        the dark look for old windows of Windows; first, as it goes into the program
cargo build -p smooth-shell --profile fast     builds in seconds, runs like the release
target\fast\nova-desktop.exe --try           beside your taskbar, no keys taken
```

Please use `--try` while working. If you do hide the taskbar and something goes wrong, `nova-desktop --restore` brings it back.

## Before you send a change

```
cargo test --workspace
```

- Logic belongs in `core`, with a test. A bug that can be tested gets a test that failed before the fix.
- A change to a view comes with a picture: `nova-desktop --render home out.png`, dark and light.
- Nothing may run while nothing happens. After a change to timers or animations, look at the processor time of an idle copy.
- Anything near the taskbar must survive `taskkill /F` at any moment.
- `unsafe` stays close to the call that needs it: in `platform`, `compose`, `dark` and the window files of `shell`. The code from WinRust (`files`,
  `picker`, `common`) has it throughout.
- Texts of the interface go through `tr("…")`, except in the code from WinRust, which has its own `t!` with the translations beside it. English is the key and for now the only language; another one is a file in `crates/core/src/lang`, one line for each text.
- New dependencies need a reason. There are few on purpose.

## Making a release

1. Write a section `## x.y.z` at the top of [CHANGELOG.md](CHANGELOG.md).
2. Set the same version in `Cargo.toml`, and run `cargo check` so that `Cargo.lock` follows.
3. Test, build, and try the build. The first line builds the Visual C++ runtime in, which a new Windows does not have,
   and keeps your user name out of the file, which otherwise has the paths of all crates in it:
   ```
   $env:RUSTFLAGS = "-C target-feature=+crt-static --remap-path-prefix=$env:USERPROFILE=~"
   cargo build --release -p nova-dark
   cargo build --release -p smooth-shell
   ```
   After a change to the dependencies also renew [licenses/THIRD-PARTY.txt](licenses/THIRD-PARTY.txt).
4. Commit, push, and publish the very file that was tried:
   `gh release create vx.y.z target/release/nova-desktop.exe LICENSE licenses/THIRD-PARTY.txt --repo KaisenSushi/nova-desktop --target (git rev-parse HEAD) --title "Nova Desktop x.y.z" --notes-file notes.md`

Copies get it when somebody presses *Check for updates*. The file must be called `nova-desktop.exe`. To take a release back,
delete it on GitHub and publish a higher number: nobody goes back to a lower one.

## Reporting a problem

Say which build of Windows you have (`winver`), how many screens and at what scaling, and whether it also happens with `--try`. If it ended by itself,
add `%LOCALAPPDATA%\Nova Desktop\crash.txt`.

## Licence

Contributions to `motion`, `shapes` and `compose` are under MIT or Apache-2.0, at the choice of whoever uses them; `files`, `picker` and `common` are under MIT or Apache-2.0 like WinRust, where they come from; everything else is under GPL-3.0.
