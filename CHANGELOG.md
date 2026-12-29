# Changelog

## Unreleased

- When Android rejects an install, `run` suggests a next step for the common
  `INSTALL_FAILED_*` codes, such as freeing space on the phone

## 0.4.4 - 2026-12-28

Reaches a server on your computer without its IP address, and accepts Flutter's own options.

- `run --reverse 3000` lets the app reach a server on your computer at `localhost:3000`,
  over USB or Wi-Fi
- `run -- --flavor dev` passes everything after `--` to `flutter run`, such as `--flavor`,
  `--dart-define` and `--dart-define-from-file`
- Release files have a signed proof that GitHub built them from the public code
- `flutterlink.exe` shows its product name and version in Windows, under Properties > Details

## 0.4.3 - 2026-12-28

Tells you when a new version is out and what is new in it.

- FlutterLink looks for a new version once a day and tells you after a command. It sends
  nothing about you
- `"check_for_updates": false` in `settings.json` turns that off
- `update` and `update --check` show what is new, also for versions you skipped
- Release pages on GitHub describe the changes

## 0.4.2 - 2026-12-28

Finds projects you moved, and lists each phone once.

- `projects` searches again by itself when a project was moved, renamed or deleted, and
  says which folder is gone
- `projects` finds apps in folders called `movies`, `music`, `library` and similar, except
  directly under the user folder
- Editing any file in `lib` now counts for "most recently edited"
- The warning about an unfinished search stays until a search finishes
- A phone connected in several ways, such as USB and Wi-Fi, counts as one device. `run`
  prefers the cable, and `disconnect` closes all its Wi-Fi connections
- When several devices are connected, `run` shows the full command to choose one

## 0.4.1 - 2026-12-25

- While an app runs, `r`, `R` and `q` work at once, without Enter
- Holding a key down no longer queues extra reloads or ends the app by force

## 0.4.0 - 2026-12-25

- `update` installs the latest version from GitHub; `update --check` only looks for one
- `version` shows the installed version and where it is

## 0.3.1 - 2026-12-25

- `pair` says to use `connect` when the phone is already paired
- `projects` explains that `*` marks the active project

## 0.3.0 - 2026-12-25

- Double-clicking `flutterlink.exe` explains how to use it instead of closing at once
- Experimental macOS version for Apple Silicon and Intel. It passes the automated tests
  but has not been used with a real phone yet

## 0.2.1 - 2026-12-25

- `connect` and `run` ask known phones directly, so they find a phone on a new port
  even when ADB does not see it
- One phone is no longer saved several times under different ports
- `projects` numbers its list, and `project <number>` selects from it
- A project name that is not found brings suggestions
- `project <name or folder>` works without `select`

## 0.2.0 - 2026-12-25

- `run`: run a Flutter app on a connected device, with hot reload and hot restart from
  the keyboard
- `reload`, `restart`, `stop`: control the running app from another terminal

## 0.1.0 - 2026-12-25

- `doctor`: check Flutter, the Android SDK, ADB and devices
- `devices`: list Android devices with model, version and connection type
- `pair`, `connect`, `disconnect`: wireless debugging for Android 11 and newer.
  Tested with a Samsung phone on Android 17 from Windows 11
- `restart-adb`: recover when the ADB server stops finding phones
- `projects`, `project add`, `project select`: find and choose Flutter apps
- `--json` output for every command
