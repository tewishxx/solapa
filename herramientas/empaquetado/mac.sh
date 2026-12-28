#!/bin/bash
# Crea dist/Solapa.app y dist/Solapa-<versión>.dmg (universal: Apple Silicon e Intel).
# Uso: herramientas/empaquetado/mac.sh [--solo-nativo]
set -euo pipefail
cd "$(dirname "$0")/../.."
VERSION=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
SALIDA="${CARGO_TARGET_DIR:-target}"
export MACOSX_DEPLOYMENT_TARGET=11.0
# Las rutas de este equipo no viajan dentro del programa. Se separan con \x1f porque pueden llevar espacios.
SEP=$(printf '\037')
RUTAS="--remap-path-prefix=$PWD=solapa$SEP--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo$SEP--remap-path-prefix=$HOME=~"
export CARGO_ENCODED_RUSTFLAGS="$RUTAS"

if [ "${1:-}" = "--solo-nativo" ]; then
  cargo build --release --locked -p solapa
  BIN="$SALIDA/release/solapa"
else
  cargo build --release --locked -p solapa --target aarch64-apple-darwin --target x86_64-apple-darwin
  BIN="$SALIDA/solapa-universal"
  lipo -create -output "$BIN" "$SALIDA"/{aarch64,x86_64}-apple-darwin/release/solapa
fi

APP=dist/Solapa.app
rm -rf "$APP" dist/dmg
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" dist/dmg
cp "$BIN" "$APP/Contents/MacOS/Solapa"
strip -S "$APP/Contents/MacOS/Solapa" 2>/dev/null
cp assets/icono/solapa.icns LICENSE LICENCIAS-TERCEROS.md "$APP/Contents/Resources/"
sed "s/@VERSION@/$VERSION/g" herramientas/empaquetado/Info.plist > "$APP/Contents/Info.plist"
for l in es en; do
  mkdir -p "$APP/Contents/Resources/$l.lproj"
  cp "herramientas/empaquetado/$l.strings" "$APP/Contents/Resources/$l.lproj/InfoPlist.strings"
done
# Sin cuenta de desarrollador: firma local, imprescindible para que arranque en Apple Silicon.
codesign --force --sign "${SOLAPA_FIRMA:--}" --identifier app.solapa.Solapa "$APP"
codesign --verify --strict "$APP"

cp -R "$APP" dist/dmg/
ln -s /Applications dist/dmg/Applications
cp assets/icono/solapa.icns dist/dmg/.VolumeIcon.icns
SetFile -a C dist/dmg 2>/dev/null || true
hdiutil create -quiet -ov -fs HFS+ -volname Solapa -srcfolder dist/dmg -format UDZO "dist/Solapa-$VERSION.dmg"
rm -rf dist/dmg
echo "dist/Solapa-$VERSION.dmg"
