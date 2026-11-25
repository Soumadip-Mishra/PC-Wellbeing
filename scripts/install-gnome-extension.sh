#!/usr/bin/env bash
# Installs the bundled PC Wellbeing Shell extension for the current user and
# enables it. For development; the app will do this itself from onboarding.
set -euo pipefail

uuid="pc-wellbeing@local"
src="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/gnome-extension/$uuid"
out="$(mktemp -d)"
trap 'rm -r "$out"' EXIT

gnome-extensions pack "$src" --out-dir="$out" --force
gnome-extensions install --force "$out/$uuid.shell-extension.zip"

if err="$(gnome-extensions enable "$uuid" 2>&1)"; then
    echo "Enabled $uuid."
else
    echo "Installed $uuid, but enabling it failed: $err"
    echo "If GNOME Shell has not loaded it yet, log out and back in, then run: gnome-extensions enable $uuid"
fi
