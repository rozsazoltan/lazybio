# lazybio

<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4" alt="Windows 10 and 11">
  <img src="https://img.shields.io/badge/status-unmaintained-orange" alt="Unmaintained">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--or--later-blue" alt="AGPL-3.0-or-later"></a>
</p>

Touch your fingerprint reader to see which saved fingerprint Windows recognizes. Give it a name so you can tell your fingerprints apart.

> [!WARNING]
> This is a **demo project**. No maintenance or support is planned.
> Outside demo mode, adding or deleting a fingerprint changes your Windows sign-in options. Keep your PIN or password available.

## Install

On Windows x64, install the latest [release](https://github.com/rozsazoltan/lazybio/releases/latest) with [marcosnils/bin](https://github.com/marcosnils/bin):

```powershell
bin install github.com/rozsazoltan/lazybio
lazybio --demo
```

Demo mode simulates a reader and saves nothing. Run `lazybio` for a real reader on Windows 10 or 11 with a WinBio-compatible driver. Enhanced Sign-in Security (ESS) fingerprint sensors are not supported.

## Usage

Press `t` to identify one fingerprint or `Shift+T` to keep testing. Capture opens in a separate console. Press `Esc` there to stop.

Use `a` to name and enroll a new fingerprint, `e` to rename the selected entry, or `d` to delete it after confirmation. Press `?` for shortcuts or run `lazybio --help` for CLI commands.

Names stay in `%LOCALAPPDATA%\lazybio\labels.json`, not on the reader. Windows handles fingerprint data through [WinBio](REFERENCES.md).

## License and acknowledgements

lazybio is licensed under [AGPL-3.0-or-later](LICENSE). Built with [Ratatui](https://ratatui.rs/) and [Crossterm](https://github.com/crossterm-rs/crossterm).
