#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Sway Things contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Puts scripts/install-from-obs.sh into the built website DIR as /install and /install.sh, so that
# `curl -fsSL https://sway-things.org/install | sh` runs the script on main. Whatever the build left there goes: people
# run this file as root, so the deploy calls this in a job that runs none of the website's npm packages
# (.github/workflows/website.yml).
#
# Usage: scripts/add-installer.sh DIR

set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "$0")/lib.sh"
help_option "$@"

if [[ $# != 1 || ! -d $1 ]]; then
  echo "usage: $0 DIR" >&2
  exit 2
fi

for name in install install.sh; do
  rm -rf "${1:?}/$name"
  install -T -m 644 "$(dirname "$0")/install-from-obs.sh" "$1/$name"
done
