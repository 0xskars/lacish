#!/bin/sh
set -eu

repo=$(CDPATH='' cd "$(dirname "$0")/.." && pwd)
test_root=$(mktemp -d "${TMPDIR:-/tmp}/lacish install test.XXXXXX")
trap 'rm -rf "$test_root"' 0
trap 'exit 1' HUP INT TERM
releases="$test_root/release fixtures"
fixtures="$releases/latest/download"
mkdir -p "$fixtures"
case "$(uname -s):$(uname -m)" in
  Linux:x86_64|Linux:amd64) asset=lacish-x86_64-unknown-linux-musl ;;
  Linux:aarch64|Linux:arm64) asset=lacish-aarch64-unknown-linux-musl ;;
  Darwin:x86_64|Darwin:amd64) asset=lacish-x86_64-apple-darwin ;;
  Darwin:arm64|Darwin:aarch64) asset=lacish-aarch64-apple-darwin ;;
  *) printf 'unsupported test host\n' >&2; exit 1 ;;
esac

write_fixture() {
  printf '%s\n' "$1" >"$fixtures/$asset"
  if command -v sha256sum >/dev/null 2>&1; then
    digest=$(sha256sum "$fixtures/$asset" | awk '{print $1}')
  else
    digest=$(shasum -a 256 "$fixtures/$asset" | awk '{print $1}')
  fi
  printf '%s  %s\n' "$digest" "$asset" >"$fixtures/SHA256SUMS"
}

write_fixture 'fixture lacish binary'

# Patch only the release endpoint and curl's protocol allow-list in a disposable copy;
# production remains HTTPS-only, while the installer exercises its normal download flow.
fixtures_url=$(printf '%s' "$releases" | sed 's/ /%20/g')
installer=$test_root/install.sh
sed "s|https://github.com/0xskars/lacish/releases/|file://$fixtures_url/|; s/--proto '=https' --proto-redir '=https'/--proto '=https,file' --proto-redir '=https,file'/" "$repo/site/install.sh" >"$installer"

# Run the installer on stdin just like the one-liner, without a preexisting bin directory.
home="$test_root/clean home"
HOME="$home" LACISH_INSTALL_DIR='' LACISH_VERSION='' sh <"$installer" >/dev/null
[ -x "$home/.local/bin/lacish" ]
cmp "$fixtures/$asset" "$home/.local/bin/lacish"
mkdir -p "$releases/download"
cp -R "$fixtures" "$releases/download/v0.1.0"

install_dir="$test_root/install bin"
mkdir -p "$install_dir"
printf 'old binary\n' >"$install_dir/lacish"
for version in 1.2 v1.2.3. v1..3 v01.2.3 v0.1.0-beta; do
  if LACISH_INSTALL_DIR="$install_dir" LACISH_VERSION="$version" sh "$installer" >"$test_root/log" 2>&1; then
    printf 'invalid version %s was accepted\n' "$version" >&2
    exit 1
  fi
  grep -q 'LACISH_VERSION must be' "$test_root/log"
done

# A valid hash repeated twice is ambiguous, even when both copies agree.
printf '%s  %s\n' "$digest" "$asset" >>"$fixtures/SHA256SUMS"
if LACISH_INSTALL_DIR="$install_dir" LACISH_VERSION='' sh "$installer" >/dev/null 2>&1; then
  printf 'duplicate checksum was accepted\n' >&2
  exit 1
fi

# A corrupted checksum must leave an existing installation untouched.
printf '%064d  %s\n' 0 "$asset" >"$fixtures/SHA256SUMS"
if LACISH_INSTALL_DIR="$install_dir" LACISH_VERSION='' sh "$installer" >/dev/null 2>&1; then
  printf 'checksum mismatch was accepted\n' >&2
  exit 1
fi
[ "$(cat "$install_dir/lacish")" = 'old binary' ] || { printf 'checksum failure replaced existing binary\n' >&2; exit 1; }

# A valid release replaces an existing installation.
write_fixture 'fixture lacish binary'
LACISH_INSTALL_DIR="$install_dir" LACISH_VERSION='' sh "$installer" >/dev/null
[ "$(cat "$install_dir/lacish")" = 'fixture lacish binary' ] || { printf 'installer did not install fixture binary\n' >&2; exit 1; }

# A later valid release updates the installed binary again.
write_fixture 'updated fixture lacish binary'
LACISH_INSTALL_DIR="$install_dir" LACISH_VERSION='' sh "$installer" >/dev/null
[ "$(cat "$install_dir/lacish")" = 'updated fixture lacish binary' ] || { printf 'installer did not update fixture binary\n' >&2; exit 1; }

# A pinned install must use the selected tag, not the latest release.
LACISH_INSTALL_DIR="$install_dir" LACISH_VERSION=v0.1.0 sh <"$installer" >/dev/null
cmp "$releases/download/v0.1.0/$asset" "$install_dir/lacish"
rm "$fixtures/SHA256SUMS"
if LACISH_INSTALL_DIR="$install_dir" LACISH_VERSION='' sh "$installer" >/dev/null 2>&1; then
  printf 'missing manifest was accepted\n' >&2
  exit 1
fi
cmp "$releases/download/v0.1.0/$asset" "$install_dir/lacish"
write_fixture 'updated fixture lacish binary'

# A directory at the executable destination must not be reported as an installation.
directory_install="$test_root/directory install bin"
mkdir -p "$directory_install/lacish"
if LACISH_INSTALL_DIR="$directory_install" LACISH_VERSION='' sh "$installer" >/dev/null 2>&1; then
  printf 'directory destination was accepted\n' >&2
  exit 1
fi
[ -d "$directory_install/lacish" ] || { printf 'directory destination was changed\n' >&2; exit 1; }
[ ! -e "$directory_install/lacish/$asset" ] || { printf 'binary was moved into the destination directory\n' >&2; exit 1; }

printf 'POSIX installer tests passed\n'
