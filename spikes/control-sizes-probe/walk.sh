#!/bin/bash
# Runs the probe on Linux and photographs each of its steps, the menus'
# included: for a menu step it clicks the middle of `menu.target`, waits
# for the menu, photographs, and closes the menu with Escape.
#
#   ./walk.sh <probe> <fonts-folder> <out-folder>
#
# Wants a display (Xvfb will do, with a Vulkan driver such as lavapipe),
# xdotool, ImageMagick's `import` and python3.
set -u
probe=${1:?the probe\'s binary}
fonts=${2:?the fonts folder}
out=${3:?the out folder}

rm -rf "$out"
mkdir -p "$out"
"$probe" "$out" "$fonts" menus >"$out/probe.log" 2>&1 &
pid=$!
sleep 4
window=$(xdotool search --onlyvisible --pid "$pid" | head -1)
[ -z "$window" ] && window=$(xdotool search --onlyvisible --name 'Control sizes probe' | head -1)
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
      xdotool mousemove "$x" "$y" click 1
      sleep 0.9
      ;;
    esac
    sleep 0.2
    import -window "$window" "$out/$step.partial.png"
    case $step in menu-*)
      sleep 0.3
      xdotool key Escape
      sleep 0.4
      xdotool mousemove 900 600
      sleep 0.2
      ;;
    esac
    # The probe goes on when the picture has its name.
    mv "$out/$step.partial.png" "$out/$step.png"
  done
  sleep 0.1
done
if kill -0 "$pid" 2>/dev/null; then
  kill "$pid"
  echo 'the probe did not end within 5 minutes' >&2
  exit 1
fi
[ -e "$out/finished.json" ] || { echo 'the probe stopped before its last step' >&2; exit 1; }
echo "steps photographed: $(find "$out" -name '*.png' | wc -l)"
