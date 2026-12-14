#!/usr/bin/env bash
# Prints the app's version, or fails if the three files that carry it
# disagree: package.json, src-tauri/tauri.conf.json and the Cargo workspace
# (src-tauri/Cargo.toml, [workspace.package]). Read-only. Used by the
# release workflow's prepare job and by scripts/check-release.sh.
#
#   scripts/release-version.sh            # prints e.g. 0.6.0
#   scripts/release-version.sh --verbose  # also prints each file's value
#
# Plain sed/awk, no node or jq, so it runs on a bare macOS (bash 3.2) too.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
verbose=0
[ "${1:-}" = "--verbose" ] && verbose=1

# The top-level "version" key: two-space indent, as both JSON files are
# formatted (a nested "version" sits deeper).
json_version() {
  sed -n 's/^  "version": *"\([^"]*\)".*$/\1/p' "$1" | head -n 1
}

cargo_version() {
  awk '
    /^\[/ { in_pkg = ($0 == "[workspace.package]") }
    in_pkg && /^version *= *"/ {
      sub(/^version *= *"/, ""); sub(/".*$/, ""); print; exit
    }
  ' "$1"
}

npm_v="$(json_version "$root/package.json")"
conf_v="$(json_version "$root/src-tauri/tauri.conf.json")"
cargo_v="$(cargo_version "$root/src-tauri/Cargo.toml")"

if [ "$verbose" = 1 ]; then
  echo "package.json                 ${npm_v:-<missing>}" >&2
  echo "src-tauri/tauri.conf.json    ${conf_v:-<missing>}" >&2
  echo "src-tauri/Cargo.toml         ${cargo_v:-<missing>}" >&2
fi

if [ -z "$npm_v" ] || [ -z "$conf_v" ] || [ -z "$cargo_v" ]; then
  echo "error: could not read the version from every file (package.json='$npm_v', tauri.conf.json='$conf_v', Cargo.toml='$cargo_v')" >&2
  exit 1
fi
if [ "$npm_v" != "$conf_v" ] || [ "$npm_v" != "$cargo_v" ]; then
  echo "error: versions disagree: package.json=$npm_v tauri.conf.json=$conf_v Cargo.toml=$cargo_v" >&2
  exit 1
fi
case "$npm_v" in
  [0-9]*.[0-9]*.[0-9]*) ;;
  *) echo "error: '$npm_v' is not a MAJOR.MINOR.PATCH version" >&2; exit 1 ;;
esac

echo "$npm_v"
