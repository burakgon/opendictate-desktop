#!/usr/bin/env bash
# Opens the one file for Linux on a screen that nobody sees: does its window come, with something in it, and does it end?
#
# Usage: packaging/linux/starts.sh FILE own|system
#   own, system: with whose GTK and WebKit, see AppRun
#
# Needs xvfb, x11-utils and dbus.
set -euo pipefail

file=$(readlink -f "$1")
libraries=$2
if [[ -z "${ON_A_SCREEN:-}" ]]; then
  ON_A_SCREEN=yes exec xvfb-run -a -s "-screen 0 1280x900x24" dbus-run-session -- "$0" "$file" "$libraries"
fi

# As somebody who has never had it.
home=$(mktemp -d)
mkdir -m 700 "$home/run"
unset XDG_CONFIG_HOME XDG_DATA_HOME XDG_CACHE_HOME WAYLAND_DISPLAY
export HOME=$home XDG_RUNTIME_DIR=$home/run OPENDICTATE_LIBRARIES=$libraries RUST_LOG=opendictate_lib=debug
log=$home/log
"$file" >"$log" 2>&1 &
program=$!

ends_badly() {
  echo "With its $libraries libraries: $*" >&2
  tail -n 60 "$log" >&2
  kill "$program" 2>/dev/null
  exit 1
}
# The page in it runs and has asked what is going on, and the window can be seen.
is_there() {
  grep -q "last_status requested by 'main'" "$log" || return 1
  local id
  for id in $(xwininfo -root -tree | awk '/"OpenDictate"/ { print $1 }'); do
    if xwininfo -id "$id" | grep -c IsViewable >/dev/null; then return 0; fi
  done
  return 1
}

for ((i = 0; ; i++)); do
  if is_there; then break; fi
  kill -0 "$program" 2>/dev/null || ends_badly "it is gone"
  ((i < 120)) || ends_badly "no window after a minute"
  sleep 0.5
done

web=$(readlink "/proc/$(pgrep -n WebKitWebProces)/exe")
case $libraries:$web in
  own:*/.mount_*) ;;
  system:/usr/lib*) ;;
  *) ends_badly "its page is shown by $web" ;;
esac

"$file" quit
for ((i = 0; i < 40; i++)); do
  if ! kill -0 "$program" 2>/dev/null; then break; fi
  sleep 0.25
done
if kill -0 "$program" 2>/dev/null; then ends_badly "it doesn't quit"; fi
if grep -q panicked "$log"; then ends_badly "something went wrong in it"; fi
echo "With its $libraries libraries: opens, shows its page with $web, and quits"
