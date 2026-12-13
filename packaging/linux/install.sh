#!/usr/bin/env bash
# Instala o programa, o atalho e os ícones na pasta do usuário, sem sudo.
# Serve para o pacote da release e para o repositório depois de
# `cargo build --release`. Rodar de novo atualiza.
set -euo pipefail
cd "$(dirname "$0")/../.."

prefix="${PREFIX:-$HOME/.local}"
applications="$prefix/share/applications"
icons="$prefix/share/icons/hicolor"
desktop="$applications/devstation.desktop"

for binary in devstation target/release/devstation; do
    [ -f "$binary" ] && break
done
if [ ! -f "$binary" ]; then
    echo "programa não encontrado: rode antes cargo build --release" >&2
    exit 1
fi
install -Dm755 "$binary" "$prefix/bin/devstation"

# A placa de vídeo escolhida na aba GPU fica no atalho: preserva ao atualizar.
gpu=""
if [ -f "$desktop" ]; then
    gpu="$(sed -n 's/^Exec=\(env DRI_PRIME=[^ ]* \).*/\1/p' "$desktop" | head -n 1)"
fi
mkdir -p "$applications"
# Caminho completo: o atalho abre mesmo com a pasta fora do PATH.
while IFS= read -r line; do
    case "$line" in
        Exec=*) printf 'Exec=%s"%s"\n' "$gpu" "$prefix/bin/devstation" ;;
        *) printf '%s\n' "$line" ;;
    esac
done <packaging/linux/devstation.desktop >"$desktop.new"
if [ -n "$gpu" ]; then
    echo "X-DevStation-Gpu=true" >>"$desktop.new"
fi
mv "$desktop.new" "$desktop"

for size in 16 32 48 64 128 256 512 1024; do
    install -Dm644 "assets/icons/hicolor/${size}x${size}/apps/devstation.png" \
        "$icons/${size}x${size}/apps/devstation.png"
done

if command -v update-desktop-database >/dev/null; then
    update-desktop-database "$applications" || true
fi
if command -v gtk-update-icon-cache >/dev/null; then
    gtk-update-icon-cache -f -t "$icons" || true
fi
echo "DevStation instalado em $prefix/bin/devstation; abra pelo menu de aplicativos."
