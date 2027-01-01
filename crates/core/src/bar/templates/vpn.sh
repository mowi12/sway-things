#!/bin/sh
# SPDX-FileCopyrightText: 2026 Sway Things contributors
# SPDX-License-Identifier: GPL-3.0-or-later
# Sway Things template: a waybar custom module. It is yours once copied; waybar runs it.
#
# The VPN and WireGuard connections NetworkManager has up, hidden while none is. Needs nmcli.
# Run it every half minute.
set -u

# nmcli writes a colon in a name as \: and a backslash as \\, so the name comes last.
active=$(nmcli -t -f TYPE,NAME connection show --active 2>/dev/null |
  sed -n -e 's/^vpn://p' -e 's/^wireguard://p' | sed 's/\\\(.\)/\1/g' |
  awk '{ printf "%s%s", sep, $0; sep = ", " }')
if [ -n "$active" ]; then
  printf '{"text": "🔒", "tooltip": "VPN: %s", "class": "up"}\n' "$(printf '%s' "$active" | sed 's/[\\"]/\\&/g')"
else
  printf '{"text": "", "class": "down"}\n'
fi
