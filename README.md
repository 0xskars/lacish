<p align="center"><img src="site/logo.svg" alt="" width="84" /></p>
<h1 align="center">Lacish</h1>
<p align="center"><strong>Remember <code>codex</code>, not the whole command.</strong><br />Save an executable, its arguments and the project directory. Find it in your terminal from anywhere.</p>
<p align="center">
  <a href="https://lacish.raffless.tech/">Website</a> ·
  <a href="https://lacish.raffless.tech/media/demo.mp4">Watch the demo (MP4)</a> ·
  <a href="https://lacish.raffless.tech/docs/">Quickstart</a> ·
  <a href="https://lacish.raffless.tech/docs/cli/">CLI</a> ·
  <a href="https://lacish.raffless.tech/docs/agents/">AI agents</a>
</p>
<p align="center">
  <a href="https://github.com/0xskars/lacish/actions/workflows/ci.yml"><img alt="CI on main" src="https://github.com/0xskars/lacish/actions/workflows/ci.yml/badge.svg?branch=main" /></a>
  <a href="https://github.com/0xskars/lacish/releases"><img alt="Latest release" src="https://img.shields.io/github/v/release/0xskars/lacish?color=70e9ff" /></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-c0fa78" /></a>
</p>

[![Lacish terminal library with a Codex usage command selected](site/media/library.png)](https://lacish.raffless.tech/media/demo.mp4)

## Install

**macOS or Linux** · x86_64 and ARM64

```sh
curl -fsSL https://lacish.raffless.tech/install.sh | sh
```

**Windows PowerShell** · x86_64 and ARM64

```powershell
irm https://lacish.raffless.tech/install.ps1 | iex
```

Check `lacish --version`. Both installers verify the binary against the release `SHA256SUMS`. [Review the installers, set PATH or build from source](https://lacish.raffless.tech/docs/install/).

## Save once. Type `codex` later.

Use OMP? From your project, check that `omp` resolves to an executable file and save its native usage command:

```sh
if path_to_omp=$(command -v omp) && test -f "$path_to_omp" && test -x "$path_to_omp"; then
  lacish add "$(command -v omp)" -n "Codex usage" -- usage --provider openai-codex
else
  echo "No OMP executable found. Try the offline demo or Git below."
fi
```

`add` runs nothing. Open `lacish` from another directory and type **codex** in the search field. Press **Tab** to inspect the program, arguments and working directory. Press **Tab** to return, then **Enter** to run `omp usage --provider openai-codex` there. Your shell stays put.

### See remaining quota, highest first

The entry above shows **OMP’s own output**. The optional [Python example](examples/codex-usage.py) gives accounts aliases like `slot-03` and sorts by **5h quota remaining**, highest first. It shows 7d quota and each window’s reset separately. Lacish launches the command; it doesn’t measure quota or route requests.

From a checkout with Git, Python 3 and stable Rust, build and try the demo on macOS or Linux. The demo runs offline without OMP or credentials:

```sh
cargo build --release --locked
sh examples/demo.sh
```

Type `codex`, select **Codex usage**, press **Tab** to preview, **Tab** to return, then **Enter**. In the offline sample, `slot-03` leads with 92% left for 5h and 77% for 7d. The temporary library disappears on exit.

![Full preview of the offline Codex usage example showing the Python script, working directory and --demo argument](site/media/detail.png)

For the report alone, run `python3 examples/codex-usage.py --demo`. Omit `--demo` to use your configured OMP. The script isn’t bundled with the binary. [Save the live report](https://lacish.raffless.tech/docs/#live-usage).

## No OMP? Try Git.

Run this in a Git checkout. Repeat in a second checkout to save the same command for both.

```sh
lacish add "$(command -v git)" -n "Git status" -- status --short --branch
```

**Windows PowerShell** with Git for Windows:

```powershell
lacish add (Get-Command git.exe -ErrorAction Stop).Source -n "Git status" -- status --short --branch
```

Open `lacish` anywhere. Type `status`, select a repo with **↑ / ↓** and press **Enter**. You’ll see that repo’s branch and changes. **F1** opens help; **Esc** backs out. [Try two disposable repos](https://lacish.raffless.tech/docs/#try-it).

## Leave a note for the next session

Find an entry with `lacish search status`. Paste its **full ID** at the prompt and check the project before editing:

```sh
printf 'Entry ID: '; read -r id && lacish show "$id" --json
```

```sh
lacish note "$id" "Check the branch before rebasing" --append
lacish search rebasing --json
lacish run "$id" --dry-run --json
```

An agent should inspect the live file and preview, then ask for explicit approval before `lacish run "$id"`. Never run the first fuzzy match automatically. `lacish mcp` exposes search and show over stdio. `--allow-notes` enables note edits, not execution. A client may send records to its model provider.

[Set up Claude Code or Codex](https://lacish.raffless.tech/docs/agents/#connect-with-mcp) · [Agent skill](skills/lacish/SKILL.md) · [Keyboard shortcuts](https://lacish.raffless.tech/docs/library/#keyboard)

## What stays local

No Lacish account, shell hooks, history capture or sync. Entries point to **live files**, not copies. Commands run with your permissions, without a sandbox. Keep secrets out of arguments, notes and other plaintext metadata.

[Locate or migrate `entries.json`](https://lacish.raffless.tech/docs/library/#storage) · [Build, test and contribute](CONTRIBUTING.md) · [Security](SECURITY.md) · [MIT license](LICENSE)
