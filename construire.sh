#!/bin/sh
# Construit le plugin X-Plane (Mac Intel et Apple Silicon), le serveur Linux
# et le programme Windows dans dist/. Nécessite « brew install mingw-w64 ».
set -e
cd "$(dirname "$0")"
# Pas de chemins personnels dans les programmes distribués.
export RUSTFLAGS="--remap-path-prefix=$HOME=~"
for cible in aarch64-apple-darwin x86_64-apple-darwin; do
    cargo build --release -p vol_ensemble_xplane --target "$cible"
done
RUSTFLAGS="$RUSTFLAGS -C linker=rust-lld" cargo build --release -p serveur --target x86_64-unknown-linux-musl
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc \
    cargo build --release -p vol-ensemble-msfs --target x86_64-pc-windows-gnu
plugin=dist/VolEnsemble/mac_x64/VolEnsemble.xpl
mkdir -p "$(dirname "$plugin")" dist/serveur dist/FlightSimulator
lipo -create -output "$plugin" target/*-apple-darwin/release/libvol_ensemble_xplane.dylib
install_name_tool -id VolEnsemble.xpl "$plugin"
codesign --force --sign - "$plugin"
cp target/x86_64-unknown-linux-musl/release/vol-ensemble-serveur dist/serveur/
cp serveur/installation/* dist/serveur/
cp target/x86_64-pc-windows-gnu/release/vol-ensemble-msfs.exe dist/FlightSimulator/vol-ensemble.exe
cp msfs/installation/* dist/FlightSimulator/
echo "Terminé : dist/VolEnsemble, dist/serveur et dist/FlightSimulator"
