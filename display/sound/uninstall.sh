#!/bin/sh
# Takes away what install.sh has installed, and restarts coreaudiod, macOS's sound server. All sound stops for a moment.
set -e
sudo rm -rf /Library/Audio/Plug-Ins/HAL/H92Projector.driver
sudo killall coreaudiod
echo "Uninstalled."
