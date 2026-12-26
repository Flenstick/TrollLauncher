#!/bin/sh
# Сборка и (с ключом --install) ярлык в меню приложений.
set -e
cd "$(dirname "$0")"
export PATH="$HOME/.blood/bin:$PATH" BLOOD_CC="$HOME/.local/wgpu-native/wgpu-cc"
blood test trolllauncher_blood.core_tests | tail -1
blood build trolllauncher_blood.main -o trolllauncher-blood
if [ "$1" = "--install" ]; then
    mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications"
    ln -sfn "$PWD/trolllauncher-blood" "$HOME/.local/bin/trolllauncher-blood"
    cat > "$HOME/.local/share/applications/trolllauncher-blood.desktop" <<D
[Desktop Entry]
Type=Application
Name=TrollLauncher Blood (тест)
Exec=$HOME/.local/bin/trolllauncher-blood
Icon=applications-games
Categories=Game;
D
fi
