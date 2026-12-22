#!/bin/sh
set -eu

RELEASE_BASE='https://github.com/0xskars/lacish/releases/latest/download'

fail() {
  printf 'lacish installer: %s\n' "$*" >&2
  exit 1
}

main() {
  case "${LACISH_VERSION:-}" in
    '') release_base=$RELEASE_BASE ;;
    v*)
      version=${LACISH_VERSION#v}
      case "$version" in
        *.*.*) ;;
        *) fail 'LACISH_VERSION must be vX.Y.Z (for example v0.1.0)' ;;
      esac
      major=${version%%.*}
      rest=${version#*.}
      minor=${rest%%.*}
      patch=${rest#*.}
      case "$patch" in
        *.*) fail 'LACISH_VERSION must be vX.Y.Z (for example v0.1.0)' ;;
      esac
      for part in "$major" "$minor" "$patch"; do
        case "$part" in
          ''|0?*|*[!0-9]*) fail 'LACISH_VERSION must be vX.Y.Z (for example v0.1.0)' ;;
        esac
      done
      release_base="https://github.com/0xskars/lacish/releases/download/$LACISH_VERSION"
      ;;
    *) fail 'LACISH_VERSION must be vX.Y.Z (for example v0.1.0)' ;;
  esac

  os=$(uname -s) || fail 'cannot detect operating system'
  arch=$(uname -m) || fail 'cannot detect processor architecture'
  case "$os:$arch" in
    Linux:x86_64|Linux:amd64) asset=lacish-x86_64-unknown-linux-musl ;;
    Linux:aarch64|Linux:arm64) asset=lacish-aarch64-unknown-linux-musl ;;
    Darwin:x86_64|Darwin:amd64) asset=lacish-x86_64-apple-darwin ;;
    Darwin:arm64|Darwin:aarch64) asset=lacish-aarch64-apple-darwin ;;
    *) fail "unsupported platform: $os/$arch" ;;
  esac

  case "${LACISH_INSTALL_DIR:-}" in
    '') install_dir=${HOME:?HOME is not set}/.local/bin ;;
    /*) install_dir=$LACISH_INSTALL_DIR ;;
    *) fail 'LACISH_INSTALL_DIR must be an absolute path' ;;
  esac
  [ -n "$install_dir" ] || fail 'installation directory is empty'

  command -v curl >/dev/null 2>&1 || fail 'curl is required'
  if command -v sha256sum >/dev/null 2>&1; then
    hash_tool=sha256sum
  elif command -v shasum >/dev/null 2>&1; then
    hash_tool=shasum
  else
    fail 'sha256sum or shasum is required'
  fi

  umask 077
  tmp=
  final_tmp=
  cleanup() {
    if [ -n "$final_tmp" ]; then
      rm -f "$final_tmp"
    fi
    if [ -n "$tmp" ]; then
      rm -rf "$tmp"
    fi
  }
  trap cleanup 0
  trap 'exit 1' HUP INT TERM
  tmp=$(mktemp -d "${TMPDIR:-/tmp}/lacish-install.XXXXXX") || fail 'cannot create temporary directory'
  binary_tmp=$tmp/$asset
  sums_tmp=$tmp/SHA256SUMS
  fetch() {
    curl -q --fail --silent --show-error --location --proto '=https' --proto-redir '=https' "$1" --output "$2" || fail "download failed: $1"
  }
  fetch "$release_base/$asset" "$binary_tmp"
  fetch "$release_base/SHA256SUMS" "$sums_tmp"

  expected=$(awk -v file="$asset" '$2 == file { if (NF != 2) exit 1; print $1; count++ } END { if (count != 1) exit 1 }' "$sums_tmp") || fail "SHA256SUMS has no unique entry for $asset"
  case "$expected" in ''|*[!0123456789abcdefABCDEF]*) fail "invalid SHA-256 entry for $asset" ;; esac
  [ "${#expected}" -eq 64 ] || fail "invalid SHA-256 entry for $asset"
  if [ "$hash_tool" = sha256sum ]; then
    actual=$(sha256sum <"$binary_tmp")
  else
    actual=$(shasum -a 256 <"$binary_tmp")
  fi
  actual=${actual%% *}
  [ "$(printf '%s' "$actual" | tr '[:upper:]' '[:lower:]')" = "$(printf '%s' "$expected" | tr '[:upper:]' '[:lower:]')" ] || fail 'SHA-256 verification failed; existing installation was not changed'

  mkdir -p "$install_dir" || fail "cannot create installation directory: $install_dir"
  if [ -d "$install_dir/lacish" ]; then
    fail "installation destination is a directory: $install_dir/lacish"
  fi
  # Stage beside the destination so the final rename stays on the same filesystem.
  final_tmp=$(mktemp "$install_dir/.lacish.tmp.XXXXXX") || fail "cannot stage binary in installation directory: $install_dir"
  cp "$binary_tmp" "$final_tmp" || fail 'cannot stage binary in installation directory'
  chmod 755 "$final_tmp" || fail 'cannot set executable permissions'
  mv -f "$final_tmp" "$install_dir/lacish" || fail 'cannot install binary'
  final_tmp=

  printf 'Installed lacish to %s/lacish\n' "$install_dir"
  case ":${PATH:-}:" in
    *:"$install_dir":*) ;;
    *)
      printf "Add this directory to your PATH to run lacish:\n  export PATH=\"%s:\$PATH\"\n" "$install_dir"
      ;;
  esac
}

main "$@"
