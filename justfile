# SPDX-FileCopyrightText: 2026 Sway Things contributors
# SPDX-License-Identifier: GPL-3.0-or-later

# List the recipes
[private]
default:
    @just --list --unsorted

# Start the app from source, with ARGS passed to it
[positional-arguments]
gui *args:
    cargo run --package sway-things-gui -- "$@"

# Show every component of the app in every state; its stylesheets reload when they are saved
gallery:
    cargo run --package sway-things-ui --example gallery

# Run the command line from source, e.g. `just cli doctor`
[positional-arguments]
cli *args:
    cargo run --package sway-things-cli -- "$@"

# Run the tests of the workspace
test:
    scripts/check-tests.sh

# Run the GUI tests of GROUPS on a private display and keep a picture of each window, e.g. `just gui-tests displays`
[positional-arguments]
gui-tests *groups:
    scripts/gui-screenshots.sh target/screenshots "$@"

# Run the fast offline checks: no tests, no sway, no network
lint:
    scripts/run-checks.sh lint

# Run every check that is safe on this machine: lint, tests, install, packaging, website; offline, never starts sway
check:
    scripts/run-checks.sh host

# Run every check, like CI: also the ones that need the network or containers (sway runs only in containers)
check-all:
    scripts/run-checks.sh all

# List every check with its level
checks:
    scripts/run-checks.sh --list

# Format Rust, Markdown, TOML, YAML and JSON files
fmt:
    scripts/check-fmt.sh --fix

# Serve the website with live reload (`npm ci --prefix website` once first); `host` also serves it to your phone,
# `preview` builds it and serves the build to your phone
website mode="":
    {{ if mode == "preview" { "npm --prefix website run build && npm --prefix website run preview:host" } else if mode == "host" { "npm --prefix website run dev:host" } else { "npm --prefix website run dev" } }}

# Collect the repository statistics, then serve the website with live reload; the stats page is /stats/. `host`
# also serves it to your phone; other arguments go to scripts/collect-stats.sh (`--no-github`)
website-stats mode="" *args:
    scripts/collect-stats.sh {{ if mode == "host" { "" } else { mode } }} {{ args }}
    npm --prefix website run {{ if mode == "host" { "dev:host" } else { "dev" } }}

# Build the binaries, the merged metadata and the translations for PREFIX (default /usr/local)
build *args:
    scripts/build.sh {{ args }}

# Install into DESTDIR/PREFIX (run `just build` first)
install:
    scripts/install.sh

# Remove what `just install` installed from DESTDIR/PREFIX
uninstall:
    scripts/install.sh --uninstall

# Fuzz the parsers for SECONDS each (needs cargo-fuzz and a C++ compiler)
fuzz seconds="60":
    scripts/fuzz.sh run {{ seconds }}
