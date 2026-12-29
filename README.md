<p align="center">
  <img src="docs/assets/banner.png" alt="FlutterLink: run Flutter on your phone, from any folder, over USB or Wi-Fi" width="100%">
</p>

[![CI](https://github.com/debudebuye/flutterlink/actions/workflows/ci.yml/badge.svg)](https://github.com/debudebuye/flutterlink/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

# FlutterLink

Run any Flutter project on your Android phone over USB or Wi-Fi, from any folder in your
terminal. Free and local-first: no account, no cloud, no telemetry.

**[Website and live demo](https://debudebuye.github.io/flutterlink/)** · **[Documentation](https://debudebuye.github.io/flutterlink/docs.html)**

<p align="center">
  <img src="docs/assets/tour-full-light.gif" alt="The usual four steps to run a Flutter app over Wi-Fi compared with flutterlink run, the install commands, then a simulated terminal and phone: check your tools, pair a phone, choose an app, run it with a local server, reload, restart and stop" width="100%">
</p>

The tour is simulated. Its text follows what FlutterLink really prints.

**Early development.** Wireless pairing, connecting and running apps work on Windows 11 with a
real Android phone, and so does running over USB. Other phones, Linux and macOS still need testing.

| Command | What it does |
|---|---|
| `flutterlink doctor` | Checks Flutter, the Android SDK, ADB and connected devices |
| `flutterlink devices` | Lists devices with model, Android version and connection type |
| `flutterlink pair [ip:port] [--code N]` | Pairs with an Android 11+ phone over Wi-Fi, connects and remembers it |
| `flutterlink connect [ip:port]` | Reconnects the last used phone, or connects to an address |
| `flutterlink disconnect [serial]` | Disconnects a Wi-Fi device |
| `flutterlink restart-adb` | Restarts the ADB server when a phone on the network is not found |
| `flutterlink projects [--scan]` | Finds and lists your Flutter apps, most recently edited first |
| `flutterlink project add [folder]` | Adds an app from any folder |
| `flutterlink project <number, name or folder>` | Chooses the active project |
| `flutterlink run [--project P] [--device D]` | Runs an app; press `r` to reload, `R` to restart or `q` to stop |
| `flutterlink run --reverse 3000` | Lets the app reach a server on your computer at `localhost:3000` |
| `flutterlink run -- --flavor dev` | Passes everything after `--` to `flutter run` |
| `flutterlink reload`, `restart`, `stop` | Controls the running app from another terminal |
| `flutterlink version` | Shows the installed version and where it is |
| `flutterlink update [--check]` | Installs the latest version from GitHub, or only checks for one |

All commands accept `--json`. Errors go to stderr and exit with a non-zero code.
`doctor` exits with 1 when a required tool is missing.

Logs, APK builds and the desktop app are planned.
See [docs/architecture.md](docs/architecture.md).

## Install

You need [ADB](https://developer.android.com/tools/releases/platform-tools), which
Android Studio includes. You do not need Rust.

On Windows 10 or 11, paste this into PowerShell:

```powershell
irm https://debudebuye.github.io/flutterlink/install.ps1 | iex
```

On macOS or 64-bit Linux, paste this into a terminal, then open a new one:

```bash
curl -fsSL https://debudebuye.github.io/flutterlink/install.sh | sh
```

This downloads the latest release, compares its checksum and adds `flutterlink` to your
PATH, so it works from any folder. It needs no administrator rights. You can read
[install.ps1](site/install.ps1) and [install.sh](site/install.sh) first. Then check your
tools with `flutterlink doctor`.

### By hand

| System | Download |
|---|---|
| Windows 10/11, 64-bit | [flutterlink-windows-x64.zip](https://github.com/debudebuye/flutterlink/releases/latest/download/flutterlink-windows-x64.zip) |
| macOS, Apple Silicon and Intel | [flutterlink-macos.tar.gz](https://github.com/debudebuye/flutterlink/releases/latest/download/flutterlink-macos.tar.gz) |
| Linux, 64-bit | [flutterlink-linux-x64.tar.gz](https://github.com/debudebuye/flutterlink/releases/latest/download/flutterlink-linux-x64.tar.gz) |

Extract it, open a terminal in the extracted folder and run `.\flutterlink doctor`
on Windows or `./flutterlink doctor` on macOS and Linux. Add the folder to your PATH to use
`flutterlink` from anywhere. It is a terminal program, so double-clicking it only shows
these steps. The program is not code-signed, so Windows or macOS may show
a warning; `SHA256SUMS.txt` on the
[release page](https://github.com/debudebuye/flutterlink/releases/latest) lets you
check the download.

## Is it safe?

FlutterLink needs no administrator rights and does not upload your code or collect data
about you. See [what it can access](https://debudebuye.github.io/flutterlink/docs.html#access)
and [how to check a download](https://debudebuye.github.io/flutterlink/docs.html#verify).
[SECURITY.md](SECURITY.md) explains how releases are protected and how to report a problem.

## Build from source

Requires Rust 1.88 or newer.

```bash
cargo build --release
cargo test --workspace
```

### Windows with the GNU toolchain

Rust's GNU toolchain does not include the assembler that its `dlltool` needs, so
a plain build stops with `error calling dlltool`. Extract these MSYS2 `mingw64`
packages into `.tools/`, giving `.tools/mingw64/bin/as.exe`: `binutils`,
`gettext-runtime`, `libiconv`, `zlib`, `zstd` and `libwinpthread`. Then, in each
new PowerShell window:

```powershell
. .\scripts\dev-env.ps1
cargo test --workspace
```

Do not use LLVM's `llvm-dlltool` instead: the build succeeds, but the programs
crash with `0xc0000005`. The MSVC toolchain should not need any of this.

## Settings

Tools are detected automatically. To override a path, create `settings.json` in
`%APPDATA%\FlutterLink` (Windows), `~/Library/Application Support/FlutterLink` (macOS)
or `~/.config/flutterlink` (Linux):

```json
{
  "flutter_sdk": "C:\\flutter",
  "android_sdk": null,
  "adb": null,
  "check_for_updates": true
}
```

FlutterLink looks on GitHub for a new version at most once a day and sends nothing about
you. Set `check_for_updates` to `false` to turn that off.

Set `FLUTTERLINK_CONFIG_DIR` to use another directory.

## Contributing

Bug reports and pull requests are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md).
Report security problems as described in [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE). FlutterLink is an independent project, not affiliated with or
endorsed by Google. Flutter and Android are trademarks of Google LLC.
