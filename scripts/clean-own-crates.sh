#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Sway Things contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Deletes what cargo built of the workspace's own crates from target/, all versions of it, and leaves the dependencies.
# CI runs it before it saves its cache: a fresh checkout builds the own crates again anyway, and each run would add
# another build of them to the cache.
#
# Usage: scripts/clean-own-crates.sh
#
# Needs cargo.

set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "$0")/lib.sh"
no_arguments "$@"

cd "$(dirname "$0")/.."

packages=()
for manifest in crates/*/Cargo.toml; do
  packages+=(--package "$(sed -n 's/^name = "\(.*\)"$/\1/p;T;q' "$manifest")")
done

cargo clean --locked "${packages[@]}"
cargo clean --locked --release "${packages[@]}"
