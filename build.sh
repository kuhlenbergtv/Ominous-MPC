#!/bin/bash
# Build TETRA for MPC (Gen2 + Gen1 universal, fleet Rust route).
#
#   ./build.sh            host engine build + host .so link (no packaging)
#   ./build.sh device     aarch64 engine + params.h + tetra.so
#   ./build.sh device32   armv7 (Gen1, hard-float) engine + tetra-arm32.so
#   ./build.sh universal  device, then device32 (both binaries, one tree)
#   ./build.sh ab         surface-dump A/B on BOTH archs (tools/ab.sh)
#   ./build.sh installtest  MPC_INSTALL_TEST installs, both archs
#                           (tools/install_test.sh)
#
# Toolchain: the shared fleet Rust toolchain via
# masterplan-clone/rust/env.sh with RUSTUP_TOOLCHAIN=stable, the offline
# cargo cache, and the workspace sysroot cross gcc (glibc <= 2.39).
set -e
cd "$(dirname "$0")"
ROOT=$PWD
export MPC_VST="${MPC_VST:-$HOME/workspace/open-mpc-restored/mpc-vst-plugins}"
WRAP=$MPC_VST/wrapper
ARM32_CROSSBIN="${ARM32_CROSSBIN:-$HOME/workspace/vt27-arm32/toolchain/crossbin}"
export PATH="$ARM32_CROSSBIN:$PATH"

source ~/workspace/masterplan-clone/rust/env.sh
export RUSTUP_TOOLCHAIN=stable

phase_host() {
  echo "== engine: host build =="
  cargo build --release --offline -p tetra-engine
  mkdir -p vst/native
  cp target/release/libtetra_engine.a vst/native/
  python3 $MPC_VST/tools/gen_vst.py vst/vst.json --params-h
  echo "== host .so link (smoke) =="
  mkdir -p vst/build/host
  gcc -O2 -Wall -Wextra -Wno-unused-parameter -fPIC -shared \
    -fvisibility=hidden -std=gnu11 -Ivst/src -Ivst/build -I"$WRAP" \
    vst/src/tetra_engine.c "$WRAP/vst2_wrap.c" \
    vst/native/libtetra_engine.a -lm -lpthread -ldl -Wl,--no-undefined \
    -o vst/build/host/tetra.so
  echo "host .so: vst/build/host/tetra.so"
}

phase_device() {
  echo "== engine: aarch64 build =="
  cargo build --release --offline -p tetra-engine --target aarch64-unknown-linux-gnu
  mkdir -p vst/native
  cp target/aarch64-unknown-linux-gnu/release/libtetra_engine.a vst/native/
  python3 $MPC_VST/tools/gen_vst.py vst/vst.json --params-h

  echo "== plugin .so: aarch64 link (family pattern) =="
  mkdir -p vst/build/aarch64
  aarch64-linux-gnu-gcc -O2 -Wall -Wextra -Wno-unused-parameter -fPIC -shared \
    -fvisibility=hidden -std=gnu11 -Ivst/src -Ivst/build -I"$WRAP" \
    vst/src/tetra_engine.c "$WRAP/vst2_wrap.c" \
    vst/native/libtetra_engine.a -lm -lpthread -ldl -Wl,--no-undefined \
    -o vst/build/aarch64/tetra.so
  aarch64-linux-gnu-strip vst/build/aarch64/tetra.so

  echo "== packaged .so checks =="
  SO=vst/build/aarch64/tetra.so
  readelf -sW "$SO" | grep -q VSTPluginMain || { echo "FAIL: no VSTPluginMain export"; exit 1; }
  readelf -V "$SO" | grep -oE "GLIBC_[0-9.]+" | sort -Vu | tail -1
  sha256sum "$SO"
}

phase_device32() {
  echo "== engine: armv7 build =="
  cargo build --release --offline -p tetra-engine --target armv7-unknown-linux-gnueabihf
  mkdir -p vst/native
  cp target/armv7-unknown-linux-gnueabihf/release/libtetra_engine.a vst/native/lib_armv7.a
  python3 $MPC_VST/tools/gen_vst.py vst/vst.json --params-h

  echo "== plugin .so: armv7 link (same wrapper, same flags, sysroot cross gcc) =="
  export PATH="$ARM32_CROSSBIN:$PATH"
  mkdir -p vst/build/armv7
  arm-linux-gnueabihf-gcc -O2 -Wall -Wextra -Wno-unused-parameter -fPIC -shared \
    -fvisibility=hidden -std=gnu11 -Ivst/src -Ivst/build -I"$WRAP" \
    vst/src/tetra_engine.c "$WRAP/vst2_wrap.c" \
    vst/native/lib_armv7.a -lm -lpthread -ldl -Wl,--no-undefined \
    -o vst/build/armv7/tetra-arm32.so
  arm-linux-gnueabihf-strip vst/build/armv7/tetra-arm32.so

  echo "== packaged .so checks =="
  SO=vst/build/armv7/tetra-arm32.so
  readelf -sW "$SO" | grep -q VSTPluginMain || { echo "FAIL: no VSTPluginMain export"; exit 1; }
  readelf -V "$SO" | grep -oE "GLIBC_[0-9.]+" | sort -Vu | tail -1
  sha256sum "$SO"
}

case "${1:-host}" in
  host) phase_host ;;
  device) phase_device ;;
  device32) phase_device32 ;;
  universal) phase_device; phase_device32 ;;
  ab) tools/ab.sh ;;
  installtest) tools/install_test.sh ;;
  *) echo "usage: $0 [host|device|device32|universal|ab|installtest]"; exit 2 ;;
esac
