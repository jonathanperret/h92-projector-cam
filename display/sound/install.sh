#!/bin/sh
# Installs the sound device "H92 projector", which display/sound/build.sh has built. It asks for your password: it copies
# one folder to /Library/Audio/Plug-Ins/HAL and restarts coreaudiod, macOS's sound server. All sound stops for a moment.
# uninstall.sh takes it away again.
set -e
bundle=${1:-$(cd "$(dirname "$0")" && pwd)/../.build/H92Projector.driver}
codesign --verify --strict "$bundle"
sudo rm -rf /Library/Audio/Plug-Ins/HAL/H92Projector.driver
sudo cp -R "$bundle" /Library/Audio/Plug-Ins/HAL/H92Projector.driver
sudo chown -R root:wheel /Library/Audio/Plug-Ins/HAL/H92Projector.driver
sudo killall coreaudiod
echo "Installed. The device shows while the program display has the camera."
