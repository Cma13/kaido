#!/bin/sh
# Instala kaido compilándolo desde GitHub con cargo.
# Uso: curl -sSf https://raw.githubusercontent.com/Cma13/kaido/main/install.sh | sh
set -eu

REPO="https://github.com/Cma13/kaido"
ROOT="${KAIDO_ROOT:-$HOME/.local}"

if ! command -v cargo >/dev/null 2>&1; then
    echo "kaido necesita Rust (cargo). Instálalo con rustup: https://rustup.rs" >&2
    exit 1
fi

echo "Compilando e instalando kaido en $ROOT/bin ..."
cargo install --git "$REPO" --locked --force --root "$ROOT"

case ":$PATH:" in
    *":$ROOT/bin:"*) ;;
    *) echo "Añade $ROOT/bin a tu PATH para usar kaido." ;;
esac
echo "Listo. Ejecuta: kaido"
