# Contributing to FlutterLink

Bug reports, ideas and pull requests are welcome. For a large change, please open
an issue first so we can agree on the approach.

## Set up

Follow [Build](README.md#build) in the README. You need neither Flutter nor a phone
to run the tests: they use a simulated `adb`.

## Before opening a pull request

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Guidelines

- Put logic in `crates/`, not in the CLI. The planned desktop app will share it.
- Start programs with an argument list, never through a shell string.
- Give errors a next step the user can take.
- Never log or save pairing codes.
- Say in the pull request whether you tested with a real device, and which one.
- Keep commits small, with short descriptive messages.

[docs/architecture.md](docs/architecture.md) explains how the parts fit together.
Everyone taking part is expected to follow the [Code of Conduct](CODE_OF_CONDUCT.md).
