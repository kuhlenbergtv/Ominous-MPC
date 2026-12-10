#!/bin/bash
# Build Ominous for MPC (Gen2 + Gen1 universal, fleet Rust route).
#
#   ./build.sh            host engine build + host .so link (no packaging)
#   ./build.sh device     aarch64 engine + params.h + ominous.so
#   ./build.sh device32   armv7 (Gen1, hard-float) engine + ominous-arm32.so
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
  cargo build --release --offline -p ominous-engine
  mkdir -p vst/native
  cp target/release/libominous_engine.a vst/native/
  python3 $MPC_VST/tools/gen_vst.py vst/vst.json --params-h
  echo "== host .so link (smoke) =="
  mkdir -p vst/build/host
  gcc -O2 -Wall -Wextra -Wno-unused-parameter -fPIC -shared \
    -fvisibility=hidden -std=gnu11 -Ivst/src -Ivst/build -I"$WRAP" \
    vst/src/ominous_engine.c "$WRAP/vst2_wrap.c" \
    vst/native/libominous_engine.a -lm -lpthread -ldl -Wl,--no-undefined \
    -o vst/build/host/ominous.so
  echo "host .so: vst/build/host/ominous.so"
}

phase_device() {
  echo "== engine: aarch64 build =="
  cargo build --release --offline -p ominous-engine --target aarch64-unknown-linux-gnu
  mkdir -p vst/native
  cp target/aarch64-unknown-linux-gnu/release/libominous_engine.a vst/native/
  python3 $MPC_VST/tools/gen_vst.py vst/vst.json --params-h

  echo "== plugin .so: aarch64 link (family pattern) =="
  mkdir -p vst/build/aarch64
  aarch64-linux-gnu-gcc -O2 -Wall -Wextra -Wno-unused-parameter -fPIC -shared \
    -fvisibility=hidden -std=gnu11 -Ivst/src -Ivst/build -I"$WRAP" \
    vst/src/ominous_engine.c "$WRAP/vst2_wrap.c" \
    vst/native/libominous_engine.a -lm -lpthread -ldl -Wl,--no-undefined \
    -o vst/build/aarch64/ominous.so
  aarch64-linux-gnu-strip vst/build/aarch64/ominous.so

  echo "== packaged .so checks =="
  SO=vst/build/aarch64/ominous.so
  readelf -sW "$SO" | grep -q VSTPluginMain || { echo "FAIL: no VSTPluginMain export"; exit 1; }
  readelf -V "$SO" | grep -oE "GLIBC_[0-9.]+" | sort -Vu | tail -1
  sha256sum "$SO"
}

phase_device32() {
  echo "== engine: armv7 build =="
  cargo build --release --offline -p ominous-engine --target armv7-unknown-linux-gnueabihf
  mkdir -p vst/native
  cp target/armv7-unknown-linux-gnueabihf/release/libominous_engine.a vst/native/lib_armv7.a
  python3 $MPC_VST/tools/gen_vst.py vst/vst.json --params-h

  echo "== plugin .so: armv7 link (same wrapper, same flags, sysroot cross gcc) =="
  export PATH="$ARM32_CROSSBIN:$PATH"
  mkdir -p vst/build/armv7
  arm-linux-gnueabihf-gcc -O2 -Wall -Wextra -Wno-unused-parameter -fPIC -shared \
    -fvisibility=hidden -std=gnu11 -Ivst/src -Ivst/build -I"$WRAP" \
    vst/src/ominous_engine.c "$WRAP/vst2_wrap.c" \
    vst/native/lib_armv7.a -lm -lpthread -ldl -Wl,--no-undefined \
    -o vst/build/armv7/ominous-arm32.so
  arm-linux-gnueabihf-strip vst/build/armv7/ominous-arm32.so

  echo "== packaged .so checks =="
  SO=vst/build/armv7/ominous-arm32.so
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
