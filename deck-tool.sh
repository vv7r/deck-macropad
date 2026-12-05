#!/usr/bin/env sh
# Launch the interactive Deck firmware & backup assistant (Linux / macOS).
# Lance l'assistant interactif de sauvegarde et de flash du Deck (Linux / macOS).
set -e
DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
exec python3 "$DIR/hardware/deck_tool.py" "$@"
