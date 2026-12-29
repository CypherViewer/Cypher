#!/bin/sh
# Run as the operator from a directory containing the built worker and service files.
set -eu
umask 077
cd "$(dirname "$0")"
bin="$HOME/.local/bin"
units="$HOME/.config/systemd/user"
mkdir -p "$bin" "$units"
install -m 700 cypher-headless "$bin/cypher-headless.new"
mv -f "$bin/cypher-headless.new" "$bin/cypher-headless"
if [ -f cypher-viewport ]; then
    install -m 700 cypher-viewport "$bin/cypher-viewport.new"
    mv -f "$bin/cypher-viewport.new" "$bin/cypher-viewport"
fi
install -m 700 cypher-login "$bin/cypher-login"
install -m 600 cypher@.service "$units/cypher@.service"
systemctl --user daemon-reload
systemctl --user enable --now cypher@main.service
