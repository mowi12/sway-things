#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Sway Things contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Checks that every file of the published release TAG is one the release workflow made for that tag, by its
# attestation: a file that was replaced or added later has none. The release workflow runs it before OBS fetches the
# files.
#
# Not named check-*: it needs a release, and `just check` runs every check script without arguments.
#
# Usage: scripts/verify-release-files.sh TAG
#
# Needs gh (logged in, or GH_TOKEN set) and the network.

set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "$0")/lib.sh"
help_option "$@"

if [[ $# -ne 1 ]]; then
  echo "usage: $0 TAG" >&2
  exit 2
fi
tag=$1
repo=${GITHUB_REPOSITORY:-mowi12/sway-things}

require gh

dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
gh release download "$tag" --repo "$repo" --dir "$dir"

for file in "$dir"/*; do
  if ! gh attestation verify "$file" --repo "$repo" --signer-workflow "$repo/.github/workflows/release.yml" \
    --source-ref "refs/tags/$tag" >/dev/null; then
    echo "error: ${file##*/} of $tag isn't a file the release workflow made for this tag" >&2
    exit 1
  fi
  echo "${file##*/}: made by the release workflow for $tag"
done
