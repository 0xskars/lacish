# Contributing

Check [existing issues](https://github.com/0xskars/lacish/issues) first. For terminal bugs, include the OS, shell, terminal size, `lacish --version` and a minimal reproduction with disposable paths. Report security issues [privately](SECURITY.md).

## Development

Install stable Rust and Cargo, then from the repository root:

```sh
cargo build --release --locked
cargo test --locked
```

## Try the offline examples

With Python 3 and Git on macOS or Linux, run these commands after the build:

```sh
python3 examples/codex-usage.py --demo
sh examples/demo.sh
```

Type `codex`, select **Codex usage**, then press **Tab**, **Tab**, **Enter**. The script ranks fixture accounts by remaining 5h quota. Return to the library, clear the query and search `status` to compare two Git repos. The demo removes its temporary library on exit.

Use `--demo` for recordings and tests. Without it, the Python example calls a configured OMP. Never use live accounts, credentials, personal paths or private repos in fixtures.

## Checks

Before sending a pull request, run the relevant CI checks:

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
python3 tests/test_codex_usage.py
python3 scripts/check_site.py
```

Run the offline installer fixtures with `sh tests/install.sh` on Linux or macOS. On Windows, after `cargo test --locked`, check both PowerShell versions with Git for Windows on PATH:

```powershell
powershell -NoProfile -File tests/install.ps1
pwsh -NoProfile -File tests/install.ps1
powershell -NoProfile -File tests/examples.ps1
pwsh -NoProfile -File tests/examples.ps1
```

The examples test uses temporary Git repos and previews an isolated `omp.exe` fixture without running OMP.

CI drives the POSIX TUI in a pseudo-terminal. To run it locally, install the pinned dependency in a virtual environment and pass the built binary:

```sh
python3 -m pip install pyte==0.8.2
python3 tests/pty_smoke.py target/release/lacish
```

## Record terminal media

Install the recorder dependencies in a virtual environment and ensure `ffmpeg` is on PATH:

```sh
python3 -m pip install -r scripts/requirements-media.txt
python3 scripts/record.py
```

Use `--font` with the path to a monospace font if needed. Review both PNGs and the MP4 in `site/media/` before submitting.

## Pull requests

- Explain the user-visible problem and behavior change; link a related issue when there is one.
- Keep the patch focused, and update relevant site guides or command examples when behavior changes.
- Prefer tests that cover observable behavior. Do not include generated build output or machine-specific configuration.
- Check that examples use the current `lacish` command and remain safe to run locally.

GitHub Actions runs formatting, lint, Rust tests, installer tests, the POSIX TUI smoke test, and a static-site check. Pull requests should pass the applicable checks before merge.

## Releases and site deployment

Before tagging, update `Cargo.toml`, `Cargo.lock`, and the `## [X.Y.Z]` section of the [changelog](CHANGELOG.md). Push the matching `vX.Y.Z` tag on the reviewed `main` commit. The workflow reruns CI and builds and smoke-tests x86_64 and ARM64 executables natively on Linux (static musl), macOS, and Windows. It publishes the six binaries, `SHA256SUMS`, and that changelog section to GitHub Releases only after all checks pass.

Cloudflare site deployment is opt-in. Set `ENABLE_CLOUDFLARE_DEPLOY` to `true` in repository variables and configure the repository secrets `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`. Wrangler deploys after the site check on `main` when the site, Wrangler config, or deploy workflow changes, or on manual dispatch from `main`. Do not put credentials in source or a pull request.
