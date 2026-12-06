#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Sway Things contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Runs the GUI tests (crates/gui/tests/gui/) on a private display and keeps a PNG of the window with every page, in
# light and dark. The display is GTK's Broadway backend, so no window opens on the desktop and no compositor is
# started. CI runs the same tests against a headless sway in scripts/check-integration.sh.
#
# Usage: scripts/gui-screenshots.sh [DIR]   (default: target/screenshots)
#
# Needs cargo and gtk4-broadwayd (part of GTK 4).

set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "$0")/lib.sh"
help_option "$@"
if (($# > 1)); then
  echo "usage: $0 [DIR]" >&2
  exit 2
fi

cd "$(dirname "$0")/.."

directory=$(realpath -m "${1:-target/screenshots}")

require gtk4-broadwayd

runtime=$(mktemp -d)
chmod 700 "$runtime"
pid=""
cleanup() {
  if [[ -n $pid ]]; then
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
  fi
  rm -rf "$runtime"
}
trap cleanup EXIT

# Nothing from a running desktop: the tests see only their stand-ins, never the session this runs in.
unset WAYLAND_DISPLAY DISPLAY SWAYSOCK I3SOCK

# The daemon and the tests get their own XDG_RUNTIME_DIR, so the daemon's socket lives in $runtime (removed on exit)
# and never meets the socket of another run. Broadway also listens on TCP port 8080 + the display number; that bind is
# what tells whether a display is free, so try the next number while the daemon exits right away.
export XDG_RUNTIME_DIR=$runtime
display=""
for number in $(seq 40 99); do
  gtk4-broadwayd ":$number" >"$runtime/broadway.log" 2>&1 &
  pid=$!
  sleep 1
  if kill -0 "$pid" 2>/dev/null; then
    display=:$number
    break
  fi
  wait "$pid" 2>/dev/null || true
  pid=""
done
if [[ -z $display ]]; then
  echo "error: gtk4-broadwayd didn't start on any display from :40 to :99, last attempt:" >&2
  cat "$runtime/broadway.log" >&2
  exit 1
fi

rm -rf "$directory"
GDK_BACKEND=broadway BROADWAY_DISPLAY=$display GSK_RENDERER=cairo SWAY_THINGS_SCREENSHOTS=$directory \
  cargo test --locked --package sway-things-gui --test gui -- --ignored
echo "Screenshots in $directory"
