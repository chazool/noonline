# Contributing to Noonline

Bug reports, fixes and improvements are welcome. By contributing you agree that
your work is released under the [MIT licence](LICENSE) and that you will follow
the [code of conduct](CODE_OF_CONDUCT.md).

Report security problems privately, as [SECURITY.md](SECURITY.md) describes.

## Reporting a bug

Open an issue with:

- the Noonline version and the macOS version;
- whether the Mac has Apple silicon or an Intel processor;
- what you did, what you expected and what happened;
- a screenshot of the menu bar if the problem is what it shows.

Logs are in `~/Library/Logs/Noonline`. They hold no clock names or places.

## Setting up

You need a Mac with macOS 13 or later, the Xcode Command Line Tools
(`xcode-select --install`) and Rust 1.88 or later.

```sh
git clone https://github.com/chazool/noonline.git
cd noonline
cargo run -p noonline
```

Set `NOONLINE_CONFIG_DIR` to a temporary directory to keep your own settings
out of the way.

## Before you open a pull request

Run the checks that the project uses:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
```

If you changed how the interface looks or behaves, also run the self-test. It
uses the app's real controls, so leave the Mac alone while it runs:

```sh
export NOONLINE_CONFIG_DIR=$(mktemp -d)
cargo run -p noonline --features dev-tools -- --self-test
```

If you changed what the menu bar item draws, look at the real menu bar after a
fresh launch, with seconds on, in light and dark. The tests cannot see
everything there.

## Guidelines

- Keep a pull request to one change, and say why it is needed.
- Time, planning and settings logic belongs in `crates/core`, which has no
  AppKit and forbids `unsafe`. Add a test there for any change in behaviour.
- In `crates/app`, every `unsafe` block needs a `SAFETY` comment. Clippy fails
  the build without one.
- State changes go through `App::update`.
- Do not add network access, analytics or new permissions.
- Do not log clock names or places.
- A new dependency needs a reason: say what it replaces and what it adds to the
  size of the app. Its licence must allow use under MIT, and it must be added to
  [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
- For a performance claim, give numbers from `scripts/bench.py` or
  `scripts/energy.py`, measured on a quiet Mac, with the old and the new build
  run in turn. [docs/performance-audit-phase-3.md](docs/performance-audit-phase-3.md)
  describes the method and its traps.
- Add a line to [CHANGELOG.md](CHANGELOG.md) for anything a user would notice.

The reasons behind the main design choices are in
[docs/decisions.md](docs/decisions.md).
