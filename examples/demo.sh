#!/bin/sh
# Run after cargo build --locked --release. Requires Git and Python 3, not OMP.
set -eu
examples=$(CDPATH='' cd "$(dirname "$0")" && pwd)
lacish=${LACISH_BIN:-"$examples/../target/release/lacish"}
if [ ! -x "$lacish" ]; then
    echo 'Build first: cargo build --locked --release' >&2
    exit 1
fi
git=$(command -v git) || { echo 'Git is required' >&2; exit 1; }
command -v python3 >/dev/null || { echo 'Python 3 is required' >&2; exit 1; }
root=$(mktemp -d "${TMPDIR:-/tmp}/lacish.XXXXXXXX")
trap 'rm -rf "$root"' EXIT
export LACISH_HOME="$root/library"
mkdir "$root/examples" "$root/Downloads"
cp "$examples/codex-usage.py" "$examples/git-status.sh" "$root/examples/"

# Never let a caller's Git worktree or index redirect the demo's staged change.
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_COMMON_DIR GIT_OBJECT_DIRECTORY GIT_CONFIG_COUNT GIT_CONFIG_PARAMETERS
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 GIT_PAGER=cat
for repo in api web; do
    git init -q --template= "$root/$repo"
done
git -C "$root/api" symbolic-ref HEAD refs/heads/feature/health
printf '%s\n' 'routes = {"GET /health": "ok"}' > "$root/api/routes.py"
git -C "$root/api" add routes.py
git -C "$root/web" symbolic-ref HEAD refs/heads/fix/navigation
printf '%s\n' '<nav><a href="/">Home</a></nav>' > "$root/web/index.html"

add() {
    "$lacish" add "$@" >/dev/null
}
add "$root/examples/codex-usage.py" -i python3 -n 'Codex usage' \
    --cwd "$root/examples" --project OMP --project-color mint -t 'quota:sky,demo:amber' \
    --notes 'omp usage --provider openai-codex' \
    -d 'Offline sample. Rank by 5h remaining; show weekly quota and both resets.' -- --demo
add "$root/examples/git-status.sh" -i sh -n 'Git status' --cwd "$root/api" \
    --project Server --project-color sky -t 'git:mint,api:sky' --notes 'Inspect staged changes.'
add "$root/examples/git-status.sh" -i sh -n 'Git status' --cwd "$root/web" \
    --project Client --project-color lilac -t 'git:mint,web:lilac' --notes 'Inspect new files.'
add "$git" -n 'Staged diff' --cwd "$root/api" -t 'review:amber' -- diff --cached
add "$git" -n 'Find routes' --cwd "$root/api" -t 'search:sky' -- grep -n GET -- '*.py'
add "$git" -n 'Untracked files' --cwd "$root/web" -t 'review:amber' -- ls-files --others --exclude-standard

cd "$root/Downloads"
"$lacish"
