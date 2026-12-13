#!/usr/bin/env bash
# Installa Spotifast Godo col pacchetto adatto alla distribuzione.
#
#   ./installa.sh            installa o aggiorna
#   ./installa.sh --rimuovi  disinstalla
set -euo pipefail
cd "$(dirname "$0")"
nome=spotifast-godo
dati="${XDG_DATA_HOME:-$HOME/.local/share}/$nome"

if command -v pacman >/dev/null; then tipo=arch
elif command -v apt-get >/dev/null; then tipo=deb
elif command -v dnf >/dev/null; then tipo=rpm
elif command -v zypper >/dev/null; then tipo=suse
else
  echo "Non riconosco questa distribuzione: servono pacman, apt, dnf o zypper."
  exit 1
fi

come_root() { if [ "$(id -u)" = 0 ]; then "$@"; else sudo "$@"; fi; }

if [ "${1:-}" = "--rimuovi" ]; then
  case $tipo in
    arch) come_root pacman -R "$nome" ;;
    deb) come_root apt-get remove "$nome" ;;
    rpm) come_root dnf remove "$nome" ;;
    suse) come_root zypper remove "$nome" ;;
  esac
  rm -rf "$dati/sfondi"
  echo "Le tue impostazioni restano in ${XDG_CONFIG_HOME:-$HOME/.config}/$nome"
  exit 0
fi

case $tipo in
  arch) come_root pacman -U ./*.pkg.tar.zst ;;
  deb) come_root apt-get install ./*.deb ;;
  rpm) come_root dnf install ./*.rpm ;;
  suse) come_root zypper install --allow-unsigned-rpm ./*.rpm ;;
esac

# Le immagini degli sfondi, solo per questo utente.
if [ -d sfondi ]; then
  mkdir -p "$dati/sfondi"
  cp sfondi/* "$dati/sfondi/"
fi
echo
echo "Fatto: trovi Spotifast Godo nel menu delle applicazioni."
command -v ffmpeg >/dev/null || echo "Per gli sfondi video installa anche ffmpeg."
