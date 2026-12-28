# FlutterLink architecture

Status: Phase 1, hot reload and hot restart are implemented. Not built yet:
logs, APK builds and the desktop app.

## Shape

One Rust engine, two thin front ends. The CLI and the Tauri app only parse input
and render output. Every decision about ADB, Flutter, devices or processes is
made in a crate under `crates/`.

```text
apps/cli ──────┐
               ├──> core ──> devices ──> adb ──────┐
apps/desktop ──┘      ├────> flutter ──────────────┼──> process_manager
                      ├────> projects ──> config   │
                      └────> logging ──> adb ──────┘
```

Dependencies point one way. No library crate prints, prompts or exits.

## Modules

| Crate | Responsibility | Main interface |
|---|---|---|
| `process_manager` | Spawn programs from an argument list (never a shell string), capture or stream output, enforce timeouts, end whole process trees | `run(spec) -> Output`, `spawn(spec) -> ManagedProcess` |
| `config` | Settings and remembered endpoints as JSON in the per-user config directory, written atomically | `Store::load`, `Store::save` |
| `adb` | Locate `adb`, build its arguments, parse its output | `Adb::locate`, `devices`, `pair`, `connect`, `disconnect`, `reverse`, `mdns_services` |
| `devices` | Merge ADB data with saved endpoints into one device model; run the pairing and connection workflows | `list`, `pair`, `connect`, `disconnect`, `reverse` |
| `flutter` | Locate the SDK, read its version, build commands, speak the `flutter run --machine` protocol | `Sdk::locate`, `RunSession` |
| `projects` | Find apps under the user folder, validate `pubspec.yaml`, keep known projects and the active one | `inspect`, `list`, `add`, `select` |
| `logging` | Parse and filter Logcat, detect crashes | `LogEntry`, `LogFilter`, `stream` |
| `core` | The `FlutterLink` facade shared by both front ends, plus `doctor` | `FlutterLink::open` |

## Decisions

**JSON files, not SQLite.** The data is a few settings, endpoints and recent
projects. SQLite would add a C build for no benefit at this size.

**`flutter run --machine` for running apps.** It exposes structured events and an
explicit `app.restart` request, covering both hot reload and hot restart. This
avoids simulating key presses and scraping terminal text.

**A session endpoint for `reload`, `restart` and `stop`.** These commands run in a
different process from `flutterlink run`. The running session listens on a
loopback port and writes that port and a random token to a file only the user can
read. Requests without the token are rejected. The accepted messages are a fixed
set and cannot carry a command to execute.

**Tool lookup order.** Configured path, then environment (`ANDROID_HOME`,
`ANDROID_SDK_ROOT`, `FLUTTER_ROOT`), then `PATH`, then standard install
locations. `doctor` reports which rule matched.

**Options after `--` go to Flutter unchanged.** Only the device and `--machine` are
refused, because FlutterLink sets them. The options can contain keys, so they are never
saved or logged.

**Pairing codes are secrets.** They are never saved or logged.

## Technical risks

| Risk | Mitigation |
|---|---|
| `flutter` is a batch file on Windows, so killing it can leave Dart processes running | Put the tree in a Windows Job Object; use a process group on Linux and macOS |
| The wireless connection port changes and differs from the pairing port | Treat saved endpoints as hints; ask the phone itself for the current port over mDNS, and use `adb mdns services` as well |
| Phones ignore multicast to save power, so ADB does not see them | Also send the mDNS question straight to the last address of each saved phone |
| mDNS is blocked by some networks and firewalls | Always accept a manual `host:port` |
| `adb connect` can report failure in text while exiting with 0 | Classify by output as well as exit code; cover with captured samples |
| ADB output varies by version | Keep parsers pure and tolerant; test them with recorded output |
| Another tool may own the ADB server | Never run `kill-server` implicitly |
| A long-running ADB server stops discovering phones after the network changes | Hint at `restart-adb`; never restart it automatically |
| The ADB server outlives FlutterLink and can hold its output open | Do not let child processes inherit our standard handles |
| The desktop front end could become a route to arbitrary execution | Typed Tauri commands only, validated in the engine; no shell plugin |

## Phase 1 order

Each step must compile, pass its tests and be tried with the real tool before the
next starts.

1. Workspace, `process_manager`, `config`
2. `adb` detection and device listing, `flutterlink doctor`, `flutterlink devices`
3. `pair`, `connect`, `disconnect` (needs a physical Android device)
4. `projects`
5. `flutter` detection, then `run` and `stop`

Hot reload and restart use the same `RunSession`.
