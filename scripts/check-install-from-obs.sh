#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Sway Things contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Tests scripts/install-from-obs.sh, the script behind https://sway-things.org/install.
#
# Without options, offline: in a clean Debian container (so nothing of this machine leaks in), the script runs with
# --dry-run under dash, bash and busybox sh against an os-release of every supported system and must print the right
# repository and commands, for a derivative those of its base; unsupported systems (another distribution, another
# architecture, an old release) must fail without changing anything; and the fingerprint it computes from the
# project's public key must be the pinned one.
#
# With --container NAME (opensuse-tumbleweed, fedora, debian-13, ubuntu-26.04, ubuntu-26.10, archlinux or all),
# online: in a clean container of that distribution, the script installs the package from the published OBS
# repository, piped into sh on a terminal (script(1)) and answering its questions and the package manager's there,
# `sway-things --version` must run, a second run must keep the repository, and --uninstall must remove the package,
# the repository and the key. Run by .github/workflows/packages.yml, since it needs the network and the published
# packages.
#
# Check level: container (see scripts/run-checks.sh)
#
# Usage: scripts/check-install-from-obs.sh [--container NAME|all]
#
# Needs docker or podman (CONTAINER_ENGINE overrides the choice).

set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "$0")/lib.sh"
help_option "$@"

cd "$(dirname "$0")/.."

script=scripts/install-from-obs.sh
fingerprint=$(sed -n 's/^KEY_FINGERPRINT=//p' "$script")

engine=$(container_engine)

# Clean images of the distributions, pinned to a digest in ci/images/Dockerfile, where Dependabot updates them.
declare -A images=()
for name in opensuse-tumbleweed fedora debian-13 ubuntu-26.04 ubuntu-26.10 archlinux; do
  images[$name]=$(sed -n "s/^FROM \([^ ]*\) AS $name\$/\1/p" ci/images/Dockerfile)
  if [[ -z ${images[$name]} ]]; then
    echo "error: ci/images/Dockerfile has no image $name" >&2
    exit 1
  fi
done

# Inside the offline container: one dry run per system and shell. EXPECTED is the pinned fingerprint.
# shellcheck disable=SC2153 # EXPECTED comes from the container's environment
offline() {
  local failures=0
  local dir shell output status
  dir=$(mktemp -d)
  # check NAME ARCH EXPECTED_EXIT PATTERN… : the dry run on the os-release $dir/NAME must exit as expected and print
  # every pattern (grep -E).
  check() {
    local name=$1 arch=$2 expected=$3
    shift 3
    local shell output status
    for shell in dash bash 'busybox sh'; do
      status=0
      output=$(SWAY_THINGS_OS_RELEASE=$dir/$name SWAY_THINGS_ARCH=$arch $shell /work/install.sh --dry-run --yes 2>&1) ||
        status=$?
      local pattern ok=1
      [[ $status == "$expected" ]] || ok=0
      for pattern in "$@"; do
        grep -qE -- "$pattern" <<<"$output" || ok=0
      done
      # Nothing but the key and the packages comes from the network: no .repo file, and no key later.
      ! grep -qE '^\+.*\.repo( |$)|gpgkey=http' <<<"$(grep -v '^+ \(write\|sudo rm\|rm\)' <<<"$output")" || ok=0
      if ((ok)); then
        echo "ok: $name ($arch) under $shell"
      else
        echo "FAILED: $name ($arch) under $shell exited $status (expected $expected); output:" >&2
        printf '%s\n' "$output" | sed 's/^/  | /' >&2
        failures=$((failures + 1))
      fi
    done
  }
  printf 'ID="opensuse-tumbleweed"\nVERSION_ID="20261118"\nPRETTY_NAME="openSUSE Tumbleweed"\n' >"$dir/tumbleweed"
  printf 'ID="opensuse-slowroll"\nVERSION_ID="20261201"\nPRETTY_NAME="openSUSE Slowroll"\n' >"$dir/slowroll"
  printf 'ID=fedora\nVERSION_ID=45\nPRETTY_NAME="Fedora Linux 45"\n' >"$dir/fedora"
  printf 'ID=fedora\nVERSION_ID=46\nREDHAT_SUPPORT_PRODUCT_VERSION=rawhide\nPRETTY_NAME="Fedora Linux 46 (Rawhide)"\n' \
    >"$dir/rawhide"
  printf 'ID=debian\nVERSION_ID="13"\nPRETTY_NAME="Debian GNU/Linux 13 (trixie)"\n' >"$dir/debian"
  printf 'ID=debian\nPRETTY_NAME="Debian GNU/Linux forky/sid"\n' >"$dir/sid"
  printf 'ID=debian\nVERSION_ID="12"\nPRETTY_NAME="Debian GNU/Linux 12 (bookworm)"\n' >"$dir/bookworm"
  printf 'ID=ubuntu\nID_LIKE=debian\nVERSION_ID="26.04"\nPRETTY_NAME="Ubuntu 26.04 LTS"\n' >"$dir/ubuntu"
  printf 'ID=ubuntu\nID_LIKE=debian\nVERSION_ID="26.10"\nPRETTY_NAME="Ubuntu 26.10"\n' >"$dir/ubuntu-26.10"
  printf 'ID=ubuntu\nID_LIKE=debian\nVERSION_ID="24.04"\nPRETTY_NAME="Ubuntu 24.04 LTS"\n' >"$dir/noble"
  printf 'ID=arch\nPRETTY_NAME="Arch Linux"\n' >"$dir/arch"
  # Derivatives, mapped to their base by what their family puts in os-release, and some that must not be.
  printf 'ID=linuxmint\nID_LIKE="ubuntu debian"\nVERSION_ID="22"\nUBUNTU_CODENAME=noble\nPRETTY_NAME="Linux Mint 22"\n' \
    >"$dir/mint-22"
  printf 'ID=linuxmint\nID_LIKE="ubuntu debian"\nVERSION_ID="23"\nUBUNTU_CODENAME=resolute\nPRETTY_NAME="Linux Mint 23"\n' \
    >"$dir/mint"
  printf 'ID=pop\nID_LIKE="ubuntu debian"\nVERSION_ID="26.10"\nUBUNTU_CODENAME=stonking\nPRETTY_NAME="Pop!_OS 26.10"\n' \
    >"$dir/pop"
  printf 'ID=linuxmint\nID_LIKE=debian\nVERSION_ID="7"\nVERSION_CODENAME=gigi\nDEBIAN_CODENAME=trixie\n%s\n' \
    'PRETTY_NAME="LMDE 7 (gigi)"' >"$dir/lmde"
  # MX writes Debian's own os-release.
  printf 'ID=debian\nVERSION_ID="13"\nVERSION_CODENAME=trixie\nPRETTY_NAME="Debian GNU/Linux 13 (trixie)"\n' >"$dir/mx"
  printf 'ID=kali\nID_LIKE=debian\nVERSION_ID="2026.4"\nVERSION_CODENAME=kali-rolling\nPRETTY_NAME="Kali GNU/Linux"\n' \
    >"$dir/kali"
  printf 'ID=endeavouros\nID_LIKE=arch\nPRETTY_NAME="EndeavourOS"\n' >"$dir/endeavouros"
  printf 'ID=manjaro-arm\nID_LIKE="manjaro arch"\nPRETTY_NAME="Manjaro ARM"\n' >"$dir/manjaro-arm"
  printf 'ID=nobara\nID_LIKE="rhel centos fedora"\nVERSION_ID=44\nPRETTY_NAME="Nobara Linux 44"\n' >"$dir/nobara"
  printf 'ID=centos\nID_LIKE="rhel fedora"\nVERSION_ID="10"\nPRETTY_NAME="CentOS Stream 10"\n' >"$dir/centos"
  printf 'ID=almalinux\nID_LIKE="rhel centos fedora"\nVERSION_ID="10.1"\nPRETTY_NAME="AlmaLinux 10.1"\n' >"$dir/alma"

  local obs='https://download\.opensuse\.org/repositories/home:/mowi12:/sway-things'
  check tumbleweed x86_64 0 "from $obs/openSUSE_Tumbleweed" "openSUSE_Tumbleweed/repodata/repomd\.xml\.key" \
    '^\+ (sudo )?rpm --import ' "^\\+ (sudo )?zypper --non-interactive addrepo --refresh --gpgcheck-strict --name Sway Things $obs/openSUSE_Tumbleweed/ home_mowi12_sway-things$" \
    '^\+ (sudo )?zypper --non-interactive install sway-things$' 'Dry run: nothing was changed'
  check tumbleweed aarch64 0 "from $obs/openSUSE_Factory_ARM" "openSUSE_Factory_ARM/repodata/repomd\.xml\.key"
  check slowroll x86_64 0 "from $obs/openSUSE_Slowroll" \
    "^\\+ (sudo )?zypper .* --gpgcheck-strict .* $obs/openSUSE_Slowroll/ home_mowi12_sway-things$"
  check slowroll aarch64 1 'Slowroll only on x86_64' 'Nothing was changed'
  check fedora x86_64 0 "from $obs/Fedora_45" \
    '^\+ write /etc/yum\.repos\.d/home:mowi12:sway-things\.repo:' '^    \[home_mowi12_sway-things\]$' \
    "^    baseurl=$obs/Fedora_45/$" '^    gpgkey=file:///etc/pki/rpm-gpg/RPM-GPG-KEY-sway-things$' '^    gpgcheck=1$' \
    '^\+ install -m 644 key\.asc /etc/pki/rpm-gpg/RPM-GPG-KEY-sway-things$' \
    '^\+ (sudo )?dnf -y install sway-things$'
  check fedora aarch64 0 "Fedora Linux 45 \\(aarch64\\)"
  check rawhide x86_64 0 "from $obs/Fedora_Rawhide"
  check debian x86_64 0 "from $obs/Debian_13" "$obs/Debian_13/Release\\.key" \
    '^\+ write /etc/apt/sources\.list\.d/sway-things\.sources:' "^    URIs: $obs/Debian_13/$" '^    Suites: /$' \
    '^    Signed-By: /etc/apt/keyrings/sway-things\.asc$' '^\+ (sudo )?apt-get -y install sway-things$'
  check sid aarch64 0 "from $obs/Debian_Unstable"
  check bookworm x86_64 1 'Debian 12 has no packages'
  check ubuntu x86_64 0 "from $obs/xUbuntu_26\\.04" "^    URIs: $obs/xUbuntu_26\\.04/$"
  check ubuntu-26.10 aarch64 0 "from $obs/xUbuntu_26\\.10"
  check noble x86_64 1 'Ubuntu 24\.04 has no packages'
  check mint-22 x86_64 1 "Linux Mint 22 isn't one of the distributions" 'Nothing was changed'
  check mint x86_64 0 'Linux Mint 23 is built on Ubuntu 26\.04 and gets its packages' "from $obs/xUbuntu_26\\.04"
  check pop x86_64 0 'built on Ubuntu 26\.10' "from $obs/xUbuntu_26\\.10"
  check lmde x86_64 0 'LMDE 7 \(gigi\) is built on Debian 13' "from $obs/Debian_13"
  check mx x86_64 0 "from $obs/Debian_13"
  check kali x86_64 1 "Kali GNU/Linux isn't one of the distributions"
  check endeavouros x86_64 0 'EndeavourOS is built on Arch Linux' "from $obs/Arch_Extra"
  check manjaro-arm aarch64 1 'for Arch Linux only on x86_64'
  check nobara x86_64 0 'Nobara Linux 44 is built on Fedora 44' "from $obs/Fedora_44"
  check centos x86_64 1 "CentOS Stream 10 isn't one of the distributions"
  check alma x86_64 1 "AlmaLinux 10\.1 isn't one of the distributions"
  check arch x86_64 0 "from $obs/Arch_Extra" "$obs/Arch_Extra/x86_64/home_mowi12_sway-things_Arch_Extra\\.key" \
    '^\+ (sudo )?pacman-key --add ' "^\\+ (sudo )?pacman-key --lsign-key $EXPECTED$" \
    '^\+ write /etc/pacman\.d/sway-things\.conf:' '^    \[home_mowi12_sway-things_Arch_Extra\]$' \
    "^    Server = $obs/Arch_Extra/x86_64$" '^\+ append to /etc/pacman\.conf:' \
    '^    Include = /etc/pacman\.d/sway-things\.conf$' '^\+ (sudo )?pacman -Syu --noconfirm --needed sway-things$'
  check arch aarch64 1 'for Arch Linux only on x86_64' 'Nothing was changed'
  check debian riscv64 1 'not riscv64'
  check debian x86_64 0 'Neither sway nor SwayFX is installed'

  # Without a terminal and without --yes, it asks nothing and stops, and says why (the container has no terminal).
  for shell in dash bash 'busybox sh'; do
    status=0
    output=$(SWAY_THINGS_OS_RELEASE=$dir/debian $shell /work/install.sh </dev/null 2>&1) || status=$?
    if ((status == 0)) || ! grep -q 'no terminal to ask on' <<<"$output"; then
      echo "FAILED: without a terminal and --yes under $shell, it exited $status and said:" >&2
      printf '%s\n' "$output" | sed 's/^/  | /' >&2
      failures=$((failures + 1))
    else
      echo "ok: no terminal, no --yes: stops and says why under $shell"
    fi
  done
  # Uninstalling on Arch takes out exactly the two lines in pacman.conf, the file and the key.
  for shell in dash bash 'busybox sh'; do
    status=0
    output=$(SWAY_THINGS_OS_RELEASE=$dir/arch SWAY_THINGS_ARCH=x86_64 $shell /work/install.sh --dry-run --yes \
      --uninstall 2>&1) || status=$?
    if ((status == 0)) &&
      grep -qE '^\+ (sudo )?sed -i -e .*install script; --uninstall removes .* /etc/pacman\.conf$' <<<"$output" &&
      grep -qE '^\+ (sudo )?rm -f /etc/pacman\.d/sway-things\.conf$' <<<"$output" &&
      grep -qE "^\\+ (sudo )?pacman-key --delete $EXPECTED$" <<<"$output"; then
      echo "ok: arch --uninstall under $shell"
    else
      echo "FAILED: arch --uninstall under $shell exited $status; output:" >&2
      printf '%s\n' "$output" | sed 's/^/  | /' >&2
      failures=$((failures + 1))
    fi
  done
  # A release without packages can still be cleaned up: the system was upgraded, or its packages ended.
  local release expected
  for release in 'bookworm:rm -f /etc/apt/sources\.list\.d/sway-things\.sources' \
    'mint-22:rm -f /etc/apt/sources\.list\.d/sway-things\.sources' \
    'centos:rm -f /etc/yum\.repos\.d/home:mowi12:sway-things\.repo'; do
    expected=${release#*:}
    release=${release%%:*}
    status=0
    output=$(SWAY_THINGS_OS_RELEASE=$dir/$release SWAY_THINGS_ARCH=riscv64 dash /work/install.sh --dry-run --yes \
      --uninstall 2>&1) || status=$?
    if ((status == 0)) && grep -qE "^\\+ (sudo )?$expected" <<<"$output"; then
      echo "ok: $release --uninstall"
    else
      echo "FAILED: $release --uninstall exited $status; output:" >&2
      printf '%s\n' "$output" | sed 's/^/  | /' >&2
      failures=$((failures + 1))
    fi
  done
  if dash /work/install.sh --bogus >/dev/null 2>&1; then
    echo "FAILED: an unknown option was accepted" >&2
    failures=$((failures + 1))
  fi

  # The fingerprint the script computes from the public key, without gpg, must be the pinned one.
  local found
  cp /work/key.asc "$dir/key.asc"
  # The wrapper reads its argument when it runs, not now.
  # shellcheck disable=SC2016
  printf '%s\n' '. /work/functions.sh' 'fingerprint "$1"' >"$dir/fingerprint.sh"
  for shell in dash bash 'busybox sh'; do
    found=$($shell "$dir/fingerprint.sh" "$dir/key.asc")
    if [[ $found == "$EXPECTED" ]]; then
      echo "ok: fingerprint under $shell"
    else
      echo "FAILED: fingerprint under $shell is '$found', not $EXPECTED" >&2
      failures=$((failures + 1))
    fi
  done
  # A key file with a second key, in a second block, in the same one, or as a subkey, is refused: rpm and apt would
  # trust both.
  cat "$dir/key.asc" "$dir/key.asc" >"$dir/two-blocks.asc"
  sed -e '1,/^$/d' -e '/^=/,$d' -e '/^-----END/,$d' "$dir/key.asc" | tr -d '\r\n' | base64 -d >"$dir/key.bin"
  {
    printf '%s\n\n' '-----BEGIN PGP PUBLIC KEY BLOCK-----'
    cat "$dir/key.bin" "$dir/key.bin" | base64
    printf '%s\n' '-----END PGP PUBLIC KEY BLOCK-----'
  } >"$dir/two-keys.asc"
  # A subkey after the primary key: its packet is the primary key's body with the tag of a public subkey (14, in the
  # old format with a two-byte length, as the key has it), before the user ID.
  {
    printf '%s\n\n' '-----BEGIN PGP PUBLIC KEY BLOCK-----'
    {
      head -c 528 "$dir/key.bin"
      printf '\271'
      head -c 528 "$dir/key.bin" | tail -c +2
      tail -c +529 "$dir/key.bin"
    } | base64
    printf '%s\n' '-----END PGP PUBLIC KEY BLOCK-----'
  } >"$dir/subkey.asc"
  # What is handed on is what was checked, whatever else the file holds: rpm also takes a block that starts in the middle
  # of a line, which the script doesn't see.
  { cat "$dir/key.asc" && printf 'x' && cat "$dir/key.asc"; } >"$dir/hidden.asc"
  # shellcheck disable=SC2016
  printf '%s\n' '. /work/functions.sh' 'fingerprint "$1" >/dev/null && armor "$1.bin"' >"$dir/checked.sh"
  for shell in dash bash 'busybox sh'; do
    if output=$($shell "$dir/checked.sh" "$dir/hidden.asc") &&
      { [[ $(grep -c 'BEGIN PGP' <<<"$output") != 1 ]] ||
        ! cmp -s "$dir/key.bin" <(grep -v -e '^-----' -e '^$' <<<"$output" | base64 -d); }; then
      echo "FAILED: more than the checked key is handed on under $shell" >&2
      failures=$((failures + 1))
    else
      echo "ok: only the checked key is handed on under $shell"
    fi
  done
  local file
  for file in two-blocks two-keys subkey; do
    if dash "$dir/fingerprint.sh" "$dir/$file.asc" >/dev/null 2>&1; then
      echo "FAILED: a key file with a second key ($file) was accepted" >&2
      failures=$((failures + 1))
    else
      echo "ok: a key file with a second key ($file) is refused"
    fi
  done
  ((failures == 0))
}

run_offline() {
  local work
  work=$(mktemp -d)
  trap 'rm -rf "$work"' RETURN
  cp "$script" "$work/install.sh"
  # The script's functions without its last line, which runs it.
  sed '$d' "$script" >"$work/functions.sh"
  cp ci/install/home_mowi12_sway-things.asc "$work/key.asc"
  # The image has dash and bash; busybox comes from Debian's archive. The dry runs themselves download nothing.
  # What runs in the container is a file of its own, not a string for `bash -c`.
  {
    echo 'set -euo pipefail'
    echo 'apt-get -qq update && apt-get -qq install -y busybox >/dev/null'
    declare -f offline
    echo offline
  } >"$work/offline.sh"
  "$engine" run --rm -e EXPECTED="$fingerprint" -e DEBIAN_FRONTEND=noninteractive -v "$work:/work:ro,z" \
    "${images[debian-13]}" bash /work/offline.sh
}

# Inside an online container: install, run, install again, uninstall.
# shellcheck disable=SC2153 # DISTRO and EXPECTED come from the container's environment
online() {
  set -euo pipefail
  # curl, and script(1) for a terminal.
  case $DISTRO in
    debian-* | ubuntu-*) apt-get -qq update && apt-get -qq install -y curl ca-certificates bsdutils >/dev/null ;;
    opensuse-*) zypper --non-interactive --quiet install curl util-linux >/dev/null ;;
    fedora) dnf -q -y install curl util-linux-script >/dev/null ;;
    # The image has curl and script(1), but no local key for pacman's keyring, which a real system has. sway goes in
    # first, as on a system someone runs it on: on a bare system pacman asks which of several packages provides a font,
    # by number, which the "y" below can't answer.
    archlinux)
      pacman-key --init >/dev/null 2>&1 && pacman-key --populate archlinux >/dev/null 2>&1
      pacman -Syu --noconfirm --quiet sway >/dev/null
      ;;
  esac
  # As the README has it: piped into sh, without --yes, on a terminal. Someone answers "y" on the terminal every few
  # seconds (zypper drops what was typed before it asks): to installing sway along, and to the package manager.
  # It stops quietly once script(1) is gone, so only script's status counts.
  (
    trap '' PIPE
    while sleep 3; do echo y 2>/dev/null || exit 0; done
  ) | SHELL=/work/piped.sh script -qe /dev/null
  sway-things --version
  # Again: the repository stays as it is, the package is kept up to date.
  local files=(/etc/apt/sources.list.d/sway-things.sources /etc/apt/keyrings/sway-things.asc
    /etc/yum.repos.d/home:mowi12:sway-things.repo /etc/pki/rpm-gpg/RPM-GPG-KEY-sway-things
    /etc/zypp/repos.d/home_mowi12_sway-things.repo) before
  before=$(cat "${files[@]}" 2>/dev/null || true)
  if [[ $DISTRO == fedora ]]; then
    # As after an upgrade of Fedora: the file still names the release before.
    sed -i 's|/Fedora_[^/]*/|/Fedora_1/|' /etc/yum.repos.d/home:mowi12:sway-things.repo
  fi
  local pacman_conf_before
  pacman_conf_before=$(cat /etc/pacman.conf 2>/dev/null || true)
  sh /work/install.sh --yes | tee /tmp/again
  case $DISTRO in
    debian-* | ubuntu-* | opensuse-* | fedora)
      # The files are written again: they must be the same as before.
      if [[ -z $before || $(cat "${files[@]}" 2>/dev/null) != "$before" ]]; then
        echo "FAILED: the second run changed the files of the repository" >&2
        exit 1
      fi
      ;;
    *)
      if ! grep -q 'is there already' /tmp/again; then
        echo "FAILED: the second run didn't keep the repository" >&2
        exit 1
      fi
      ;;
  esac
  # pacman.conf has one line of ours after both runs, and the second run left it as it was.
  if [[ $DISTRO == archlinux ]]; then
    if [[ $(grep -cxF 'Include = /etc/pacman.d/sway-things.conf' /etc/pacman.conf) != 1 ]] ||
      [[ $(cat /etc/pacman.conf) != "$pacman_conf_before" ]]; then
      echo "FAILED: /etc/pacman.conf doesn't include the repository exactly once, or the second run changed it" >&2
      exit 1
    fi
    cp /etc/pacman.conf /tmp/pacman.conf.installed
  fi
  sh /work/install.sh --yes --uninstall
  # bash remembers where it found sway-things.
  hash -r
  if command -v sway-things >/dev/null; then
    echo "FAILED: sway-things is still installed" >&2
    exit 1
  fi
  for file in /etc/apt/sources.list.d/sway-things.sources /etc/apt/keyrings/sway-things.asc \
    /etc/yum.repos.d/home:mowi12:sway-things.repo /etc/zypp/repos.d/home_mowi12_sway-things.repo \
    /etc/pki/rpm-gpg/RPM-GPG-KEY-sway-things \
    /etc/pacman.d/sway-things.conf; do
    if [[ -e $file ]]; then
      echo "FAILED: $file is still there" >&2
      exit 1
    fi
  done
  # rpm 4 names the key after the last eight digits of its fingerprint, rpm 6 after all of them.
  if command -v rpm >/dev/null &&
    { grep -qi -e "^gpg-pubkey-${EXPECTED: -8}-" -e "^gpg-pubkey-$EXPECTED-" < <(rpm -q gpg-pubkey 2>/dev/null) ||
      grep -qi "^$EXPECTED" < <(rpmkeys --list 2>/dev/null); }; then
    echo "FAILED: the signing key is still in rpm's keyring" >&2
    exit 1
  fi
  if [[ $DISTRO == archlinux ]]; then
    # Only our two lines are gone from pacman.conf, and the key from pacman's keyring.
    # The image has no diff.
    if [[ $(grep -v -e '^Include = /etc/pacman.d/sway-things.conf$' -e '^# Sway Things, from its install script' \
      /tmp/pacman.conf.installed) != "$(cat /etc/pacman.conf)" ]]; then
      echo "FAILED: --uninstall changed more of /etc/pacman.conf than its two lines" >&2
      exit 1
    fi
    if pacman-key --list-keys "$EXPECTED" >/dev/null 2>&1; then
      echo "FAILED: the signing key is still in pacman's keyring" >&2
      exit 1
    fi
  fi
  echo "ok: $DISTRO installs, runs, installs again and uninstalls"
}

run_online() {
  local name=$1
  [[ -n ${images[$name]:-} ]] || {
    echo "error: unknown container $name" >&2
    exit 2
  }
  echo "==> $name"
  local work
  work=$(mktemp -d)
  trap 'rm -rf "$work"' RETURN
  cp "$script" "$work/install.sh"
  # As the README has it, piped into sh. script(1) runs $SHELL when it is given no command (the util-linux of Debian
  # 13 has no `-- command`), so this is the program it runs, not a `-c` string.
  printf '%s\n' '#!/bin/sh' 'cat /work/install.sh | sh' >"$work/piped.sh"
  chmod +x "$work/piped.sh"
  {
    declare -f online
    echo online
  } >"$work/online.sh"
  "$engine" run --rm -e DISTRO="$name" -e EXPECTED="$fingerprint" -v "$work:/work:ro,z" "${images[$name]}" \
    bash /work/online.sh
}

case ${1:-} in
  '') run_offline ;;
  --container)
    [[ -n ${2:-} ]] || {
      echo "usage: $0 [--container NAME|all]" >&2
      exit 2
    }
    if [[ $2 == all ]]; then
      for name in opensuse-tumbleweed fedora debian-13 ubuntu-26.04 ubuntu-26.10 archlinux; do
        run_online "$name"
      done
    else
      run_online "$2"
    fi
    ;;
  *)
    echo "usage: $0 [--container NAME|all]" >&2
    exit 2
    ;;
esac
