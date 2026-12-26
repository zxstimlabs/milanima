#!/bin/bash
# Runs the pinned Blood compiler, or a program built with it, shut in: no network, nothing in the home folder
# but this repository to read, and nothing but .studio/ and assets/ to write. Blood is pre-alpha software.
#
#   studio/blood.sh check|build|test ...    the compiler, inside the bloodshot workspace
#   studio/blood.sh exec <program> ...      a built program, from the repository root
#
# SHAPES names a folder with more .blood files to build along with studio/src.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd -P)"
kit="$root/.studio/bloodshot"
blood="$(echo "$kit"/.toolchain/blood-*/bin/blood)"
[[ -x "$blood" ]] || { echo "Blood is not installed yet. Run: bun run studio:setup" >&2; exit 1; }
mkdir -p "$root/.studio/tmp" "$root/.studio/cache" "$root/.studio/home" "$root/assets"

rules="(version 1)
(allow default)
(deny network*)
(deny file-read-data (subpath \"$HOME\"))
(deny file-write* (subpath \"$HOME\"))
(allow file-read-data (subpath \"$root\"))
(allow file-write* (subpath \"$root/.studio\") (subpath \"$root/assets\"))"

export TMPDIR="$root/.studio/tmp" BLOOD_CACHE_DIR="$root/.studio/cache" BLOOD_OFFLINE=1 BLOOD_TOOLCHAIN=local
run() { HOME="$root/.studio/home" sandbox-exec -p "$rules" "$@"; }

if [[ "${1:-}" == exec ]]; then
  shift
  cd "$root" && run "$@"
else
  # A package has to be a real folder inside the workspace, so the sources are copied in.
  rm -rf "$kit/studio" && cp -R "$root/studio/src" "$kit/studio"
  if [[ -n "${SHAPES:-}" ]]; then cp "$SHAPES"/*.blood "$kit/studio/"; fi
  cd "$kit" && run "$blood" "$@"
fi
