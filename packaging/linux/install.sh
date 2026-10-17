#!/usr/bin/env bash
# Instala o atalho e o ícone no menu do usuário (Linux). O binário não é copiado:
# ele precisa estar no PATH (por exemplo, `cargo install --path .`).
set -euo pipefail
cd "$(dirname "$0")/../.."

prefix="${PREFIX:-$HOME/.local}"
applications="$prefix/share/applications"
icons="$prefix/share/icons/hicolor"

install -Dm644 packaging/linux/devstation.desktop "$applications/devstation.desktop"
for size in 16 32 48 64 128 256 512 1024; do
    install -Dm644 "assets/icons/hicolor/${size}x${size}/apps/devstation.png" \
        "$icons/${size}x${size}/apps/devstation.png"
done

if command -v update-desktop-database >/dev/null; then
    update-desktop-database "$applications"
fi
if command -v gtk-update-icon-cache >/dev/null; then
    gtk-update-icon-cache -f -t "$icons"
fi
echo "atalho instalado em $applications/devstation.desktop"
