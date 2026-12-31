#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Sway Things contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Lints the GitHub Actions workflows with actionlint. If shellcheck is installed, actionlint also checks the shell code
# in `run:` steps. Every action and reusable workflow of another repository has to be pinned to a full commit SHA, with
# its version behind it for Dependabot and the reader.
#
# Check level: lint (see scripts/run-checks.sh)
#
# Usage: scripts/check-workflows.sh
#
# Needs actionlint (https://github.com/rhysd/actionlint); shellcheck is optional.

set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "$0")/lib.sh"
no_arguments "$@"

cd "$(dirname "$0")/.."

unpinned=$(grep -rnE '^[[:space:]]*(-[[:space:]]+)?["'\'']?uses["'\'']?[[:space:]]*:' .github/workflows |
  grep -vE 'uses: (\./[^[:space:]]+|[A-Za-z0-9_./-]+@[0-9a-f]{40} # v[0-9][^[:space:]]*)$' || true)
if [[ -n $unpinned ]]; then
  echo "error: not pinned to a full commit SHA with the version behind it (uses: owner/name@SHA # v1.2.3):" >&2
  printf '%s\n' "$unpinned" >&2
  exit 1
fi

require actionlint

actionlint
