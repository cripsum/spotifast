#!/usr/bin/env bash
# Compila Spotifast Godo su Linux e prepara la cartella pronta all'uso.
#
#   ./godo/compila-linux.sh             con MilkDrop
#   ./godo/compila-linux.sh --no-milkdrop
set -euo pipefail
cd "$(dirname "$0")/.."

opzioni=(--release --locked)
pacchetti_arch="base-devel rustup alsa-lib pipewire libxkbcommon wayland clang"
pacchetti_debian="build-essential pkg-config libasound2-dev libpipewire-0.3-dev libxkbcommon-dev libwayland-dev libgl1-mesa-dev clang libclang-dev"
pacchetti_fedora="gcc-c++ alsa-lib-devel pipewire-devel libxkbcommon-devel wayland-devel mesa-libGL-devel clang clang-devel"
servono=(cc pkg-config clang)
if [[ "${1:-}" == "--no-milkdrop" ]]; then
  opzioni+=(--no-default-features)
else
  servono+=(cmake)
  pacchetti_arch+=" cmake"; pacchetti_debian+=" cmake"; pacchetti_fedora+=" cmake"
fi

mancano=()
for comando in "${servono[@]}"; do
  command -v "$comando" >/dev/null || mancano+=("$comando")
done
if command -v pkg-config >/dev/null; then
  for libreria in alsa libpipewire-0.3 xkbcommon wayland-client; do
    pkg-config --exists "$libreria" || mancano+=("$libreria")
  done
fi
command -v cargo >/dev/null || mancano+=("cargo (https://rustup.rs)")
if ((${#mancano[@]})); then
  echo "Mancano: ${mancano[*]}"
  echo "Arch:    sudo pacman -S --needed $pacchetti_arch"
  echo "Debian:  sudo apt install $pacchetti_debian"
  echo "Fedora:  sudo dnf install $pacchetti_fedora"
  exit 1
fi

cargo build "${opzioni[@]}"

uscita="dist/spotifast-godo-linux-$(uname -m)"
rm -rf "$uscita"
mkdir -p "$uscita"
cp target/release/spotifast "$uscita/"
cp -r godo/sfondi "$uscita/"
cp LICENSE godo/LEGGIMI.txt "$uscita/"
tar -C dist -czf "$uscita.tar.gz" "$(basename "$uscita")"
echo
echo "Fatto: $uscita.tar.gz"
command -v ffmpeg >/dev/null || echo "Per gli sfondi video installa anche ffmpeg."
