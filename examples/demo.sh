#!/bin/sh
# Run from the source directory after cargo build --locked --release.
set -eu
lacish="$PWD/target/release/lacish"
if [ ! -x "$lacish" ]; then
    echo 'Build first: cargo build --locked --release' >&2
    exit 1
fi
if [ -n "${LACISH_DEMO_ROOT:-}" ]; then
    root=$LACISH_DEMO_ROOT
else
    root=$(mktemp -d "${TMPDIR:-/tmp}/lacish-demo.XXXXXXXX")
    trap 'rm -rf "$root"' EXIT
fi
mkdir -p "$root"
export LACISH_HOME="$root/library"
mkdir -p "$root/northstar/tools" "$root/harbor" "$root/Downloads"
printf 'Northstar Studio\n' > "$root/northstar/project.txt"
printf 'invoice,total\nINV-1042,128.50\nINV-1048,72.00\nINV-1051,249.50\n' > "$root/northstar/invoices.csv"
printf 'Harbor Goods\n' > "$root/harbor/project.txt"
printf 'invoice,total\nINV-2081,315.00\nINV-2084,86.25\n' > "$root/harbor/invoices.csv"
cd "$root/northstar"
cat > 'tools/invoice summary.sh' <<'SCRIPT'
#!/bin/sh
set -eu
project=$(cat project.txt)
awk -F, -v project="$project" '
    NR > 1 { count++; total += $2 }
    END {
        printf "Project: %s\nInvoices: %d\nTotal: $%.2f\n", project, count, total
    }
' invoices.csv
SCRIPT
"$lacish" add 'tools/invoice summary.sh' -i sh -n 'Invoice summary' \
    -t fin:mint,month:sky --project 'Northstar' --project-color sky \
    --notes 'Review invoices.' >/dev/null
"$lacish" add 'tools/invoice summary.sh' -i sh -n 'Invoice summary' \
    -t fin:mint,wh:rose --project 'Harbor' --project-color lilac \
    --notes 'Check wholesale.' --cwd "$root/harbor" >/dev/null
cd "$root/Downloads"
"$lacish"
