#!/bin/sh
# Тесты и сборка окна
set -e
cd "$(dirname "$0")"
export PATH="$HOME/.blood/bin:$PATH" BLOOD_CC="$HOME/.local/wgpu-native/wgpu-cc"
blood test trolllauncher_blood.core_tests | tail -1
blood build trolllauncher_blood.main -o trolllauncher-blood
