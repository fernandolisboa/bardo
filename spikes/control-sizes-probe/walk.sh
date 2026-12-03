#!/bin/bash
# Runs the probe on Linux and photographs each of its steps, the menus'
# included: for a menu step it clicks the middle of `menu.target`, waits
# for the menu, photographs, and closes the menu with Escape.
#
#   ./walk.sh <probe> <fonts-folder> <out-folder>
#
# X11 only, on a screen of at least 1000 x 700 (Xvfb will do, with a
# Vulkan driver such as lavapipe). It takes the pointer and the keyboard
# while it runs. Wants xdotool, ImageMagick's `import` and python3.
set -u
probe=${1:?the probe\'s binary}
fonts=${2:?the fonts folder}
out=${3:?the out folder}

for tool in xdotool import python3; do
  command -v "$tool" >/dev/null || { echo "$tool is not installed" >&2; exit 1; }
done

stop() {
  echo "$1" >&2
  kill "$pid" 2>/dev/null
  [ -e "$out/stopped.json" ] && cat "$out/stopped.json" >&2
  tail -n 20 "$out/probe.log" >&2
  exit 1
}

mkdir -p "$out"
# Only what a walk writes: the folder is the caller's.
rm -f "$out"/*.json "$out"/*.png "$out"/*.partial "$out"/probe.log
"$probe" "$out" "$fonts" menus >"$out/probe.log" 2>&1 &
pid=$!

window=
for _ in $(seq 60); do
  window=$(xdotool search --onlyvisible --pid "$pid" 2>/dev/null | head -1)
  [ -z "$window" ] && window=$(xdotool search --onlyvisible --name 'Control sizes probe' 2>/dev/null | head -1)
  [ -n "$window" ] && break
  kill -0 "$pid" 2>/dev/null || break
  sleep 0.5
done
[ -n "$window" ] || stop 'the probe opened no window'
xdotool windowmove "$window" 0 0

deadline=$((SECONDS + 300))
while kill -0 "$pid" 2>/dev/null && [ "$SECONDS" -lt "$deadline" ]; do
  for sheet in "$out"/*.json; do
    [ -e "$sheet" ] || continue
    step=$(basename "$sheet" .json)
    case $step in finished | stopped | *.after) continue ;; esac
    [ -e "$out/$step.png" ] && continue
    case $step in menu-*)
      read -r x y < <(python3 - "$sheet" <<'PY'
import json, sys
target = json.load(open(sys.argv[1]))["measures"]["menu.target"]
print(int(target["x"] + target["w"] / 2), int(target["y"] + target["h"] / 2))
PY
      )
      [ -n "${y:-}" ] || stop "$step has no menu.target"
      xdotool mousemove --window "$window" "$x" "$y" click 1
      sleep 0.9
      ;;
    esac
    sleep 0.2
    import -window "$window" "$out/$step.partial.png"
    case $step in menu-*)
      sleep 0.3
      xdotool key Escape
      sleep 0.4
      xdotool mousemove --window "$window" 900 600
      sleep 0.2
      ;;
    esac
    # The probe goes on when the picture has its name.
    mv "$out/$step.partial.png" "$out/$step.png"
  done
  sleep 0.1
done
kill -0 "$pid" 2>/dev/null && stop 'the probe did not end within 5 minutes'
[ -e "$out/finished.json" ] || stop 'the probe stopped before its last step'
for sheet in "$out"/menu-*.after.json; do
  grep -q '"menu.row"' "$sheet" || stop "$(basename "$sheet") has no menu.row: the menu did not open"
done
echo "steps photographed: $(find "$out" -name '*.png' | wc -l)"
