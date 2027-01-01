#!/bin/sh
# SPDX-FileCopyrightText: 2026 Sway Things contributors
# SPDX-License-Identifier: GPL-3.0-or-later
# Sway Things template: a waybar custom module. It is yours once copied; waybar runs it.
#
# A bell with the number of notifications while there are any, and the state of Do Not Disturb.
#
#   notifications.sh swaync   JSON for waybar, a line at every change (needs swaync-client)
#   notifications.sh mako     JSON for waybar once, run it every few seconds (needs makoctl)
#   notifications.sh toggle   mako's Do Not Disturb on or off (click), redraws the bar (signal 8)
#
# The state is waybar's "alt" and class: none, notification, dnd-none or dnd-notification. Without
# a running mako it prints nothing, which hides the module.
set -u

signal=8
mode=do-not-disturb

# mako's bell; fails while mako doesn't run.
of_mako() {
  modes=$(makoctl mode 2>/dev/null) || return 1
  count=$(makoctl list 2>/dev/null | grep -c '^Notification [0-9]')
  state=none text='' tooltip='No notifications'
  if [ "$count" -gt 0 ]; then
    state=notification text=" $count" tooltip="Notifications: $count"
  fi
  if printf '%s\n' "$modes" | grep -x "$mode" >/dev/null; then
    state=dnd-$state tooltip="$tooltip, Do Not Disturb is on"
  fi
  printf '{"text": "%s", "alt": "%s", "tooltip": "%s", "class": "%s"}\n' "$text" "$state" "$tooltip" "$state"
}

# swaync's bell, once.
of_swaync() {
  count=$(swaync-client -sw -c 2>/dev/null) || return 1
  case $count in
  '' | *[!0-9]*) return 1 ;;
  esac
  state=none text='' tooltip='No notifications'
  if [ "$count" -gt 0 ]; then
    state=notification text=" $count" tooltip="Notifications: $count"
  fi
  if [ "$(swaync-client -sw -D 2>/dev/null)" = true ]; then
    state=dnd-$state tooltip="$tooltip, Do Not Disturb is on"
  fi
  printf '{"text": "%s", "alt": "%s", "tooltip": "%s", "class": "%s"}\n' "$text" "$state" "$tooltip" "$state"
}

case ${1:-} in
swaync)
  # mako runs in its place: waybar starts this again after a while.
  if ! pgrep -x swaync >/dev/null 2>&1 && of_mako; then
    exit 0
  fi
  # swaync prints the number always; a 0 is left out here, waybar's formats can't.
  swaync-client -swb |
    sed -u -e 's/"text": "0"/"text": ""/' -e 's/"text": "\([1-9]\)/"text": " \1/'
  ;;
mako)
  # swaync may run in its place.
  of_mako || of_swaync || exit 0
  ;;
toggle)
  makoctl mode -t "$mode" >/dev/null 2>&1 || swaync-client -sw -d >/dev/null 2>&1
  pkill -RTMIN+$signal -x waybar 2>/dev/null
  ;;
*)
  echo "usage: $0 swaync|mako|toggle" >&2
  exit 2
  ;;
esac
