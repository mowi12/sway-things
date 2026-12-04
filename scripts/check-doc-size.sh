#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Sway Things contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Checks that no Markdown file of the repository is larger than 40 KB (40960 bytes, about 10,000 tokens), so that an
# agent can read each one whole in one call, and a person finds the part they came for. A file past the limit gets
# split as CONTRIBUTING.md ("Documentation") describes. CHANGELOG.md is left out: it is the history of the releases,
# only ever added to at the top, and never read whole.
#
# Check level: lint (see scripts/run-checks.sh)
#
# Usage: scripts/check-doc-size.sh
#
# Needs git.

set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "$0")/lib.sh"
no_arguments "$@"

cd "$(dirname "$0")/.."

require git

readonly limit=40960

failed=0
while IFS= read -r file; do
  [[ $file == CHANGELOG.md || ! -f $file ]] && continue
  size=$(wc -c <"$file")
  if ((size > limit)); then
    echo "error: $file has $size bytes, $((size - limit)) more than the limit of $limit (40 KB); split it as" \
      "CONTRIBUTING.md#documentation describes" >&2
    failed=1
  fi
done < <(repo_files '*.md')

if ((failed)); then
  exit 1
fi
echo "Every Markdown file is within $limit bytes."
