#!/bin/bash
# Crea la versión de Windows (x64) desde macOS o Linux.
#   windows.sh exe            compila dist/Solapa.exe; necesita LLVM_MINGW=<carpeta de llvm-mingw, ucrt>
#   windows.sh msi [exe]      crea dist/Solapa-<versión>-x64.msi; necesita wixl (paquete msitools)
set -euo pipefail
cd "$(dirname "$0")/../.."
VERSION=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
AQUI=herramientas/empaquetado
mkdir -p dist
# Las rutas de este equipo no viajan dentro del programa. Se separan con \x1f porque pueden llevar espacios.
SEP=$(printf '\037')
RUTAS="--remap-path-prefix=$PWD=solapa$SEP--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo$SEP--remap-path-prefix=$HOME=~"

case "${1:-}" in
exe)
  T=x86_64-pc-windows-gnullvm
  SUMA=2ad091dc17a94084f160656f1bedd7fb76dbe0691e6a2908bd952cd94695b8e2
  export PATH="${LLVM_MINGW:?falta la carpeta de llvm-mingw}/bin:$PATH"
  export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=x86_64-w64-mingw32-clang
  export CARGO_ENCODED_RUSTFLAGS="-Ctarget-feature=+crt-static$SEP$RUTAS"
  export GPUI_SHADERS_DIR="$PWD/$AQUI/sombreadores"
  cargo fetch --locked --target $T
  FUENTE=$(ls "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/gpui_renderer_d3d11-0.3.0/src/shaders.hlsl | head -1)
  if ! openssl dgst -sha256 "$FUENTE" | grep -q "$SUMA"; then
    echo "Los sombreadores de GPUI han cambiado: hay que recompilar $AQUI/sombreadores" >&2
    exit 1
  fi
  cargo build --release --locked -p solapa --target $T
  llvm-strip -o dist/Solapa.exe "${CARGO_TARGET_DIR:-target}/$T/release/solapa.exe"
  echo dist/Solapa.exe
  ;;
msi)
  wixl -a x64 -D Version="$VERSION" -D Binario="${2:-dist/Solapa.exe}" -D Icono=assets/icono/solapa.ico \
    -o "dist/Solapa-$VERSION-x64.msi" $AQUI/windows.wxs
  echo "dist/Solapa-$VERSION-x64.msi"
  ;;
*)
  sed -n '2,4p' "$0"
  exit 1
  ;;
esac
