#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Sway Things contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Asks npm for the known security advisories of the npm packages of the website (website/) and of the check tools
# (tools/). It names every package with one and fails on a high or critical one. None of these packages is part of the
# app or of the published site: they run while the site is built and the checks run. cargo-deny doesn't read them.
#
# Check level: network (see scripts/run-checks.sh)
#
# Usage: scripts/check-npm-audit.sh
#
# Needs npm (it reads the package-lock.json files, so nothing has to be installed) and jq.

set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "$0")/lib.sh"
no_arguments "$@"

cd "$(dirname "$0")/.."

require npm jq

failed=false
for directory in tools website; do
  # npm audit exits with 1 on any advisory; what it says counts.
  report=$(npm audit --prefix "$directory" --package-lock-only --json || true)
  if ! jq --exit-status '.vulnerabilities' <<<"$report" >/dev/null 2>&1; then
    echo "error: npm couldn't check $directory/:" >&2
    printf '%s\n' "$report" >&2
    exit 1
  fi
  echo "$directory/:"
  jq --raw-output '
    [.vulnerabilities[] | . as $package | .via[] | objects | {severity, name: $package.name, title, url}]
    | unique | if length == 0 then "  no advisories" else .[] | "  \(.severity): \(.name): \(.title) (\(.url))" end
  ' <<<"$report"
  if jq --exit-status '[.vulnerabilities[] | select(.severity == "high" or .severity == "critical")] | length > 0' \
    <<<"$report" >/dev/null; then
    failed=true
  fi
done
if $failed; then
  echo "error: a high or critical advisory: update the package, or the one that brings it" >&2
  exit 1
fi
