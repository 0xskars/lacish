# Contributing

Thanks for helping make Lacish better. Bug reports, focused improvements, and documentation fixes are welcome. Before opening an issue or pull request, check existing [issues](https://github.com/0xskars/lacish/issues) and keep changes scoped to the problem at hand.

## Development

Install stable Rust and Cargo, then from the repository root:

```sh
cargo build --release --locked
cargo test --locked
```

Before sending a pull request, run the project CI checks:

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
python3 scripts/check_site.py
```

Run the offline installer fixtures with `sh tests/install.sh` on Linux or macOS. On Windows run both `powershell -NoProfile -File tests/install.ps1` and `pwsh -NoProfile -File tests/install.ps1`.

The optional POSIX TUI smoke test uses a real terminal. Install its pinned Python dependency and pass the built binary:

```sh
python3 -m pip install pyte==0.8.2
python3 tests/pty_smoke.py target/release/lacish
```

To record terminal media, install the recorder dependencies and ensure `ffmpeg` is on your PATH:

```sh
python3 -m pip install -r scripts/requirements-media.txt
python3 scripts/record.py
```

Use `python3 scripts/record.py --font /path/to/JetBrainsMono-Regular.ttf` to select a monospace font explicitly. CI installs Python dependencies for its checks; install the recorder requirements above when recording media locally.

The smoke test runs the TUI and `examples/demo.sh` in temporary fixtures. Do not put personal paths, secrets, or real customer data in tests or demo output.

## Pull requests

- Explain the user-visible problem and behavior change; link a related issue when there is one.
- Keep the patch focused, and update relevant site guides or command examples when behavior changes.
- Prefer tests that cover observable behavior. Do not include generated build output or machine-specific configuration.
- Check that examples use the current `lacish` command and remain safe to run locally.

GitHub Actions runs formatting, lint, Rust tests, installer tests, the POSIX TUI smoke test, and a static-site check. Pull requests should pass the applicable checks before merge.

## Releases and site deployment

Before tagging, update `Cargo.toml`, `Cargo.lock`, and the `## [X.Y.Z]` section of the [changelog](CHANGELOG.md). Push the matching `vX.Y.Z` tag on the reviewed `main` commit. The workflow reruns CI and builds and smoke-tests x86_64 and ARM64 executables natively on Linux (static musl), macOS, and Windows. It publishes the six binaries, `SHA256SUMS`, and that changelog section to GitHub Releases only after all checks pass.

Cloudflare site deployment is opt-in. Set `ENABLE_CLOUDFLARE_DEPLOY` to `true` in repository variables and configure the repository secrets `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`. Wrangler deploys after the site check on `main` when the site, Wrangler config, or deploy workflow changes, or on manual dispatch from `main`. Do not put credentials in source or a pull request.

For security-sensitive reports, do not open a public issue; follow [SECURITY.md](SECURITY.md).
