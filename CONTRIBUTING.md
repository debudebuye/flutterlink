# Contributing to FlutterLink

Bug reports, ideas and pull requests are welcome. For a large change, please open
an issue first so we can agree on the approach.

## Set up

Follow [Build](README.md#build-from-source) in the README. You need neither Flutter nor a phone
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

## Releasing (maintainers)

1. Set `version` in `Cargo.toml`, run `cargo check` to update `Cargo.lock`, and move
   the "Unreleased" entries in `CHANGELOG.md` under the new version. Start with one
   sentence that sums it up, then list what users gain. Users see this text in the
   update notice, in `flutterlink update` and on the release page. Preview the page with
   `sh scripts/release-notes.sh 0.1.0`.
2. Commit and push to `main`. When CI has passed there, also on Apple Silicon, push a
   matching tag:

   ```bash
   git tag v0.1.0
   git push origin v0.1.0
   ```

GitHub runs the tests, builds the Windows, macOS and Linux files and publishes them. A tag
with a dash, such as `v0.2.0-beta.1`, becomes a pre-release. To test the build without
publishing, run the Release workflow by hand from the Actions tab.
