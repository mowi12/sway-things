#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Sway Things contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Fuzzes the parsers of untrusted files with cargo-fuzz, one target in fuzz/fuzz_targets/ each: sway_config reads a
# config and the files it includes from memory, wireguard reads a WireGuard .conf file, kanshi_config copies the
# profiles of a kanshi config, settings_import imports an export. CI calls `lint` and `run` on every change; the
# scheduled workflow (.github/workflows/fuzz.yml) runs longer, keeps the corpus, and turns what it finds into issues
# with `triage` and `report`.
#
#   [--target NAME] COMMAND  run COMMAND for the target NAME only; without it, for every target (reproduce needs one)
#
#   lint                    clippy and cargo-deny on the fuzz crate (fuzz/, a workspace of its own)
#   run [SECONDS]           fuzz each target for SECONDS (default 60) from fuzz/seeds/TARGET/, for sway_config also the
#                           sample configs of ci/integration/, and the corpus in fuzz/corpus/TARGET/; an input that
#                           panics, takes longer than 10 s or more than 2 GB lands in fuzz/artifacts/TARGET/ and fails
#                           the run
#   minimize                minimize the corpus
#   reproduce FILE          run the target once on FILE, which shows the panic
#   triage DIR              minimize each input in fuzz/artifacts/TARGET/ and write what to report about it to DIR
#   report DIR [--dry-run]  open a Bug issue for each input in DIR, or comment on the open issue with the same title;
#                           with --dry-run, only print the issues and comments
#
# Needs cargo (stable is enough: the target runs without a sanitizer, as the parser has no unsafe code), cargo-fuzz, a
# C++ compiler for libFuzzer (c++, or clang++ if there's no c++) and the GLib headers (the core writes GSettings with
# GIO); lint needs clippy and cargo-deny. report needs only gh (logged in, or GH_TOKEN set); it targets the repository
# of the current checkout, or GH_REPO=owner/name if set.

set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "$0")/lib.sh"
help_option "$@"

usage() {
  echo "usage: $0 [--target NAME] lint | run [SECONDS] | minimize | reproduce FILE | triage DIR | report DIR [--dry-run]" >&2
  exit 2
}

cd "$(dirname "$0")/.."

readonly all_targets=(sway_config wireguard kanshi_config settings_import)
readonly timeout=10
readonly rss_limit_mb=2048
readonly title_pattern="^Fuzzer: [A-Za-z0-9 _./:-]+ in the [A-Za-z ]+ parser\$"

# Sets what differs between the targets for the target $1.
use_target() {
  target=$1
  corpus=fuzz/corpus/$target
  artifacts=fuzz/artifacts/$target
  seeds=fuzz/seeds/$target
  case $target in
    sway_config)
      # Larger than the sample configs bundled with their includes; big enough to reach the parser's limits.
      max_len=65536
      parser="the sway config parser"
      ;;
    wireguard)
      # A WireGuard file with many peers is a few kilobytes.
      max_len=16384
      parser="the WireGuard file parser"
      ;;
    kanshi_config)
      max_len=16384
      parser="the kanshi config parser"
      ;;
    settings_import)
      max_len=16384
      parser="the settings import parser"
      ;;
    *)
      echo "error: unknown target $target; the targets: ${all_targets[*]}" >&2
      exit 2
      ;;
  esac
  title_suffix="in $parser"
  libfuzzer=(-dict="fuzz/$target.dict" "-max_len=$max_len" "-timeout=$timeout" "-rss_limit_mb=$rss_limit_mb")
}

# Sets the target whose parser the report's title $1 names; fails for a title of no target.
use_target_of_title() {
  local name
  for name in "${all_targets[@]}"; do
    use_target "$name"
    if [[ $1 == *" $title_suffix" ]]; then
      return
    fi
  done
  echo "error: no target for the title \"$1\"" >&2
  exit 1
}

need() {
  require "$@"
}

# What cargo fuzz needs to build the target: no sanitizer, and the target of the Rust toolchain (cargo-fuzz's release
# binary is built for musl and would otherwise build for that).
setup_build() {
  need cargo cargo-fuzz
  if ! command -v "${CXX:-c++}" >/dev/null && command -v clang++ >/dev/null; then
    export CXX=clang++
  fi
  host=$(rustc -vV | sed -n 's/^host: //p')
  build=(--sanitizer none --target "$host")
}

# Writes the sample configs of ci/integration/ as seeds to $1: each one as the main config, followed by every other
# sample config as a file it can include, at its path relative to ci/integration/.
bundle_samples() {
  local out=$1 main other
  local -a configs
  mapfile -t configs < <(git ls-files -- 'ci/integration/*.conf')
  rm -rf "$out"
  mkdir -p "$out"
  for main in "${configs[@]}"; do
    {
      cat "$main"
      for other in "${configs[@]}"; do
        if [[ $other != "$main" ]]; then
          printf '\n#=> %s\n' "${other#ci/integration/}"
          cat "$other"
        fi
      done
    } >"$out/$(tr / _ <<<"${main#ci/integration/}")"
  done
}

lint() {
  need cargo cargo-deny
  setup_build
  cargo clippy --manifest-path fuzz/Cargo.toml --locked --target "$host" -- -D warnings
  cargo deny --manifest-path fuzz/Cargo.toml --locked check
}

run() {
  local seconds=${1:-60}
  if [[ ! $seconds =~ ^[0-9]+$ ]] || ((seconds < 1 || seconds > 21600)); then
    echo "error: SECONDS must be a number from 1 to 21600" >&2
    exit 2
  fi
  setup_build
  local -a extra=()
  if [[ $target == sway_config ]]; then
    extra=(fuzz/target/samples)
    bundle_samples "${extra[0]}"
  fi
  mkdir -p "$corpus" "$artifacts"
  # New inputs go to the first directory, the corpus; the seeds stay as they are.
  cargo fuzz run "${build[@]}" "$target" "$corpus" "$seeds" "${extra[@]}" -- "${libfuzzer[@]}" \
    "-max_total_time=$seconds" "-artifact_prefix=$artifacts/" -print_final_stats=1
}

minimize() {
  setup_build
  mkdir -p "$corpus"
  cargo fuzz cmin "${build[@]}" "$target" "$corpus" -- "${libfuzzer[@]}"
}

reproduce() {
  setup_build
  cargo fuzz run "${build[@]}" "$target" "$1" -- "${libfuzzer[@]}"
}

# Where the target panicked, as `crates/core/src/…:LINE:COLUMN`, from the output of a run on $1. Only characters of
# a path are kept, so nothing of the input itself gets into an issue title.
panic_location() {
  local binary=fuzz/target/$host/release/$target location
  location=$("$binary" "${libfuzzer[@]}" -runs=1 "$1" 2>&1 |
    grep -oE 'panicked at [A-Za-z0-9_./-]+:[0-9]+:[0-9]+' | head -n 1 | sed -E 's/^panicked at //; s#^.*/(crates|fuzz)/#\1/#' ||
    true)
  if [[ $location =~ ^[A-Za-z0-9_./-]+:[0-9]+:[0-9]+$ ]]; then
    echo "$location"
  fi
}

# The number of the last report triage wrote, across the targets.
count=0

triage() {
  local out=$1 input name kind minimized location title candidate size smallest
  setup_build
  cargo fuzz build "${build[@]}" "$target"
  shopt -s nullglob
  mkdir -p "$out"
  for input in "$artifacts"/crash-* "$artifacts"/timeout-* "$artifacts"/oom-* "$artifacts"/leak-*; do
    name=${input##*/}
    kind=${name%%-*}
    minimized=$input
    if [[ $kind == crash ]]; then
      location=$(panic_location "$input")
      # tmin writes each smaller input that still crashes to minimized-from-SHA1 (of the input before). The smallest
      # that panics at the same place is used, as a step can end on another crash. With -dict, tmin's steps write
      # empty inputs, so it runs without.
      rm -f "$artifacts"/minimized-from-*
      cargo fuzz tmin "${build[@]}" "$target" "$input" --runs 1000 -- "-timeout=$timeout" \
        "-rss_limit_mb=$rss_limit_mb" || true
      smallest=$(wc -c <"$input")
      for candidate in "$artifacts"/minimized-from-*; do
        size=$(wc -c <"$candidate")
        if [[ -n $location ]] && ((size > 0 && size < smallest)) &&
          [[ $(panic_location "$candidate") == "$location" ]]; then
          minimized=$candidate
          smallest=$size
        fi
      done
      if [[ -n $location ]]; then
        title="Fuzzer: panic at $location $title_suffix"
      else
        title="Fuzzer: crash $title_suffix"
      fi
    elif [[ $kind == timeout ]]; then
      title="Fuzzer: timeout $title_suffix"
    elif [[ $kind == oom ]]; then
      title="Fuzzer: out of memory $title_suffix"
    else
      title="Fuzzer: memory leak $title_suffix"
    fi
    count=$((count + 1))
    mkdir -p "$out/$count"
    cp "$minimized" "$out/$count/input"
    printf '%s\n' "$kind" >"$out/$count/kind"
    printf '%s\n' "$title" >"$out/$count/title"
    echo "$name: $title"
  done
}

# After triage of every target: says whether there is something to report.
triage_done() {
  if ((count == 0)); then
    echo "No inputs in fuzz/artifacts/"
  elif [[ -n ${GITHUB_OUTPUT-} ]]; then
    # In a workflow, tells the next job that there is something to report.
    echo "found=true" >>"$GITHUB_OUTPUT"
  fi
}

# How an input of the target looks, for the issue.
input_note() {
  case $target in
    sway_config)
      # shellcheck disable=SC2016 # the backticks are Markdown
      echo 'The input is a config: a line `#=> PATH` starts a file it can include (see `fuzz/fuzz_targets/sway_config.rs`).'
      ;;
    *) echo "The input is one file (see \`fuzz/fuzz_targets/$target.rs\`)." ;;
  esac
}

# What the parser did, for the issue.
describe() {
  case $1 in
    crash) echo "panics" ;;
    timeout) echo "takes longer than $timeout s" ;;
    oom) echo "takes more than $rss_limit_mb MB of memory" ;;
    *) echo "leaks memory" ;;
  esac
}

# The input in $1 as a block to paste into a shell, or a note if it's too big for an issue.
reproducer() {
  local size encoded
  size=$(wc -c <"$1")
  encoded=$(base64 --wrap 76 "$1")
  if ((${#encoded} > 40000)); then
    echo "The input ($size bytes) is too big for an issue; it is in the \`fuzz-inputs\` artifact of the run."
    return
  fi
  cat <<TEXT
Save the input ($size bytes) as \`input.conf\`:

\`\`\`sh
base64 --decode >input.conf <<'INPUT'
$encoded
INPUT
\`\`\`
TEXT
  if ((size <= 1024)); then
    cat <<TEXT

As bytes:

\`\`\`text
$(od -A x -t x1 -v "$1")
\`\`\`
TEXT
  fi
}

report() {
  local dir=$1 dry_run=${2:-} report kind title existing number found_title run
  if [[ -n $dry_run && $dry_run != --dry-run ]]; then
    usage
  fi
  run=${RUN_URL:-a local run}
  local body
  # The titles of the issues opened in this run, as hashes so they compare as words.
  local -a open=() created=()
  if [[ -z $dry_run ]] || gh auth status >/dev/null 2>&1; then
    need gh
    mapfile -t open < <(gh issue list --state open --limit 500 --json number,title --jq '.[] | "\(.number)\t\(.title)"')
  fi
  shopt -s nullglob
  for report in "$dir"/*/; do
    kind=$(head -n 1 "$report/kind")
    title=$(head -n 1 "$report/title")
    # The title was made by triage; don't trust a file that says otherwise.
    if [[ ! $title =~ $title_pattern || ! $kind =~ ^(crash|timeout|oom|leak)$ ]]; then
      echo "error: unexpected report in $report" >&2
      exit 1
    fi
    use_target_of_title "$title"
    if [[ " ${created[*]} " == *" $(sha1sum <<<"$title" | cut -c1-40) "* ]]; then
      echo "Skipped another input for \"$title\", opened in this run"
      continue
    fi
    existing=""
    for found_title in "${open[@]}"; do
      number=${found_title%%$'\t'*}
      if [[ ${found_title#*$'\t'} == "$title" ]]; then
        existing=$number
        break
      fi
    done

    if [[ -n $existing ]]; then
      body=$(
        cat <<BODY
The scheduled fuzzer found another input on which $parser $(describe "$kind"), in $run.

$(reproducer "$report/input")
BODY
      )
      if [[ -n $dry_run ]]; then
        printf '==> Would comment on #%s (%s):\n%s\n\n' "$existing" "$title" "$body"
      else
        gh issue comment "$existing" --body-file - <<<"$body"
      fi
      continue
    fi

    body=$(
      cat <<BODY
### Is there an existing issue for this?

- [X] I have searched the existing issues

### What happened?

The scheduled fuzzer found an input on which $parser $(describe "$kind"), in $run.

### Steps to reproduce

$(reproducer "$report/input")

Then run \`scripts/fuzz.sh --target $target reproduce input.conf\`. $(input_note)

### What did you expect?

The parser reads any input to the end or up to one of its limits, without a panic, in less than $timeout s and $rss_limit_mb MB.

### Sway Things version

Commit ${GITHUB_SHA:-$(git rev-parse HEAD)}

### Compositor

sway

### Compositor version

Not needed: the parser runs without a compositor.

### Distribution

The runner of the workflow run.

### Output of \`sway-things doctor\`

Not needed: the fuzzer runs the parser on input in memory.

### Anything else?

Opened by the scheduled fuzzing workflow. Further inputs with the same title are added as comments while this issue is open.
BODY
    )
    if [[ -n $dry_run ]]; then
      printf '==> Would open "%s":\n%s\n\n' "$title" "$body"
    elif ! gh issue create --title "$title" --type Bug --label area:core --body-file - <<<"$body"; then
      echo "warning: can't open the issue with the type Bug, opening it without" >&2
      gh issue create --title "$title" --label area:core --body-file - <<<"$body"
    fi
    created+=("$(sha1sum <<<"$title" | cut -c1-40)")
  done
}

targets=("${all_targets[@]}")
if [[ ${1-} == --target ]]; then
  use_target "${2:-$(usage)}"
  targets=("$2")
  shift 2
fi

# Runs "$@" for each target.
each_target() {
  local name
  for name in "${targets[@]}"; do
    use_target "$name"
    "$@"
  done
}

case "${1-}" in
  lint) lint ;;
  run) each_target run "${2-}" ;;
  minimize) each_target minimize ;;
  reproduce)
    if ((${#targets[@]} != 1)); then
      echo "error: reproduce needs --target NAME" >&2
      exit 2
    fi
    use_target "${targets[0]}"
    reproduce "${2:-$(usage)}"
    ;;
  triage)
    each_target triage "${2:-$(usage)}"
    triage_done
    ;;
  report) report "${2:-$(usage)}" "${3-}" ;;
  *) usage ;;
esac
