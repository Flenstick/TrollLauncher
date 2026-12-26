#!/usr/bin/env bash
# Окно лаунчера на языке Blood → apps/app-native/blood-ui.tar.zst (build.rs вшивает его в Linux-сборку).
# Нужны компилятор Blood 0.0.23 (~/.blood) и wgpu-native (~/.local/wgpu-native, clang-обёртка wgpu-cc).
#
# Рабочая копия окна — ~/Projects/trolllauncher-blood (или BLOOD_UI_SRC); если она есть, её исходники
# сначала переносятся в apps/blood-ui, и собирается всегда то, что лежит в этом репозитории.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
src="$root/apps/blood-ui"
work="${BLOOD_UI_SRC:-$HOME/Projects/trolllauncher-blood}"
wgpu="${WGPU_NATIVE:-$HOME/.local/wgpu-native}"
if [ -d "$work/app" ]; then
    mkdir -p "$src"
    rsync -a --delete --include=/app/ --include=/assets/ --include=/pkg/ --include=/workspace.blood --include=/build.sh \
        --include=/README.md --include=/.gitignore --exclude='/*' "$work/" "$src/"
fi
(cd "$src" && ./build.sh)

stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
install -m755 "$src/trolllauncher-blood" "$stage/trolllauncher-blood"
install -m755 "$(find "$wgpu/" -name libwgpu_native.so | head -n1)" "$stage/libwgpu_native.so"
strip --strip-unneeded "$stage/trolllauncher-blood" "$stage/libwgpu_native.so"
cp -r "$src/assets" "$stage/assets"
cp "$src/pkg/LICENSE-blood" "$stage/LICENSE-blood"
# одинаковые исходники — одинаковый архив: от него зависит размер патчей автообновления
tar -C "$stage" --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner -cf - . \
    | zstd -19 --long=27 -T0 -q -f -o "$root/apps/app-native/blood-ui.tar.zst"
ls -la "$root/apps/app-native/blood-ui.tar.zst"
