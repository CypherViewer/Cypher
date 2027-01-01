#!/bin/sh
set -eu
cd "$(dirname "$0")"
umask 077
dir="$HOME/.local/share/cypher-admin"
state="$HOME/.local/state/cypher-admin"
mkdir -p "$dir" "$state" "$HOME/.local/bin" "$HOME/.config/systemd/user"
chmod 700 "$dir" "$state"
if [ -n "${1:-}" ]; then
    printf 'CYPHER_ORIGIN=%s\n' "${1%/}" > "$state/config"
fi
test -s "$state/config" || { echo 'Provide the dashboard origin as the first argument.' >&2; exit 1; }
test -x "$dir/venv/bin/python" || python3 -m venv "$dir/venv"
"$dir/venv/bin/python" -m pip install -q 'aiohttp==3.14.5'
assets=../../../assets/branding
test -f "$assets/cypher-animation.frames" || assets=.
install -m 600 "$assets/cypher-animation.frames" "$assets/cypher-icon.png" "$assets/cypher-rain-atlas.png" "$dir/"
stars=../../../assets/stars
test -f "$stars/stars.bin" || stars=.
install -m 600 "$stars/stars.bin" "$stars/milky_way.bin" "$stars/LICENSE-TYCHO2.md" "$dir/"
# A desktop build exports the same compiled polygons as the native map.
# A lightweight worker has no Agni overlay and needs no viewer executable.
if [ -s sectors.json ]; then
    install -m 600 sectors.json "$dir/sectors.json"
elif [ -x "$HOME/.local/bin/cypher-desktop" ]; then
    timeout 30 env -u DISPLAY -u WAYLAND_DISPLAY "$HOME/.local/bin/cypher-desktop" --export-map-atlas > "$dir/sectors.json.next"
    test -s "$dir/sectors.json.next"
    mv "$dir/sectors.json.next" "$dir/sectors.json"
fi
install -m 600 sectors.js people.js people.css camera-tools.js globe.js nearby.js nearby.css conversations.js conversations.css server.py stream.js render.py maptiles.py controller.js controller.css pathing.js pathing.css prefs-pointer.js prefs.js prefs-input.js prefs.css avatar.js avatar.css floaters.js floaters.css index.html style.css panels.js panels.css toolbar.js toolbar.css places.js places.css social.js social.css notifications.js notifications.css viewer-actions.js viewer-actions.css build-tools.js build-tools.css director.js director.css audio.js audio.css ground.js app.js graphics.js viewport.js "$dir/"
install -m 700 cypher-code ../deploy/cypher-promote-viewer "$HOME/.local/bin/"
install -m 600 ../deploy/desktop.conf ../deploy/assistant.conf "$dir/"
install -m 600 cypher-viewport@.service cypher-promote@.service "$HOME/.config/systemd/user/"
install -m 600 cypher-admin.service "$HOME/.config/systemd/user/"
systemctl --user daemon-reload
systemctl --user enable cypher-admin.service
systemctl --user restart cypher-admin.service
