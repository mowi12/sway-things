#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Sway Things contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Says how much of a change needs which kind of review, as a Markdown table: the lines changed since BASE by the harm a
# mistake in them does. It only informs and never fails on a large change. Generated files are left out.
#
# Usage: scripts/report-review.sh [BASE]   (default: origin/main)
#
# Needs git.

set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "$0")/lib.sh"
help_option "$@"

if (($# > 1)); then
  echo "usage: $0 [BASE]" >&2
  exit 2
fi
base=${1:-origin/main}

cd "$(dirname "$0")/.."

if ! git rev-parse --verify --quiet "$base^{commit}" >/dev/null; then
  echo "error: unknown base: $base" >&2
  exit 1
fi

# The group of the file $1, or nothing for a generated one.
group_of() {
  case "$1" in
    Cargo.lock | */Cargo.lock | */package-lock.json | po/* | data/man/* | data/completions/* | ci/integration/*) ;;
    crates/*/tests/* | */tests.rs | */tests/* | */stand_in.rs | */stand_in/* | crates/architecture/*) echo tests ;;
    crates/core/src/apply/* | crates/core/src/state/* | crates/core/src/outputs/* | crates/core/src/session/* | \
      crates/core/src/power/lock_screen/* | crates/core/src/power/idle/* | crates/core/src/dbus.rs | \
      crates/core/src/atomic.rs | crates/core/src/shared.rs | crates/cli/src/idle.rs | scripts/install*.sh | \
      scripts/add-installer.sh | website/public/install* | .github/workflows/*) echo lines ;;
    crates/gui/* | crates/ui/* | website/*) echo screen ;;
    *.md) echo docs ;;
    *) echo rest ;;
  esac
}

declare -A lines=([lines]=0 [rest]=0 [screen]=0 [tests]=0 [docs]=0)
declare -A files=([lines]=0 [rest]=0 [screen]=0 [tests]=0 [docs]=0)
careful=()
while IFS=$'\t' read -r -d '' added removed file; do
  # A binary file has no lines.
  [[ $added != - ]] || continue
  group=$(group_of "$file")
  [[ -n $group ]] || continue
  changed=$((added + removed))
  lines[$group]=$((lines[$group] + changed))
  files[$group]=$((files[$group] + 1))
  if [[ $group == lines ]]; then
    careful+=("$changed"$'\t'"$file")
  fi
done < <(git diff --numstat --no-renames -z "$base...HEAD")

row() {
  printf '| %s | %s | %s | %s |\n' "$2" "${lines[$1]}" "${files[$1]}" "$3"
}

echo "### Changed lines by the review they need"
echo
echo "| Part | Lines | Files | Review |"
echo "| --- | ---: | ---: | --- |"
row lines "Can lose settings, lock out or install something wrong" "line by line"
row rest "The rest of the core, the command line and the scripts" "read the core of the change"
row screen "Pages, components, website" "look at it, with \`just gui\` or the screenshots"
row tests "Tests" "do they fail without the change?"
row docs "Documentation" "does it describe the new state?"
if ((${#careful[@]})); then
  echo
  echo "To read line by line:"
  echo
  printf '%s\n' "${careful[@]}" | sort -rn | while IFS=$'\t' read -r changed file; do
    echo "- \`$file\` ($changed)"
  done
fi
if ((lines[lines] + lines[rest] + lines[screen] > 1000)); then
  echo
  echo "More than 1,000 lines besides tests and documentation. Unless it only moves code, look for a place to split it."
fi
