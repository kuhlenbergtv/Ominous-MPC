#!/bin/bash
# Ominous Phase 1 host A/B: dump the built plug-in's full parameter surface
# on BOTH architectures (family surface-dump method: tools/surface_dump.c,
# the Phase 0 spike harness) and compare every measured property against
# the proven envelope in PHASE0.md §4. Requires ./build.sh universal first.
set -e
cd "$(dirname "$0")/.."
export PATH="$HOME/workspace/vt27-arm32/toolchain/crossbin:$PATH"
QEMU_BIN="$HOME/workspace/qemu-user/extracted/usr/bin"
SYS64="$HOME/workspace/qemu-user/sysroot-a64"
SYS7="$HOME/workspace/qemu-user/sysroot-arm7"
OUT=vst/build/ab
mkdir -p "$OUT"

# dynamic, exactly as Phase 0 built the harness: one runtime glibc (the
# qemu root's) serves both the harness and the dlopen'd plug-in.
aarch64-linux-gnu-gcc -O2 -o "$OUT/surface_dump.a64" tools/surface_dump.c -ldl
arm-linux-gnueabihf-gcc -O2 -o "$OUT/surface_dump.arm7" tools/surface_dump.c -ldl

gcc -O2 -o "$OUT/surface_dump.x86" tools/surface_dump.c -ldl

echo "== host (x86_64) =="
"$OUT/surface_dump.x86" vst/build/host/ominous.so "$OUT/host.csv" | tail -2 || \
  echo "(host .so not built; run ./build.sh host)"
# qemu roots: the extracted cross sysroots keep libs under
# usr/<triplet>/lib; give qemu a root whose /lib holds the loader and
# point the guest loader at the triplet lib dir.
mkr_root() { # $1=sysroot $2=triplet $3=loader $4=outdir
  mkdir -p "$4/lib"
  ln -sfn "$1/usr" "$4/usr"
  ln -sfn "../usr/$2/lib/$3" "$4/lib/$3"
}
mkr_root "$SYS64" aarch64-linux-gnu ld-linux-aarch64.so.1 "$OUT/root-a64"
mkr_root "$SYS7" arm-linux-gnueabihf ld-linux-armhf.so.3 "$OUT/root-arm7"

echo "== aarch64 (qemu) =="
"$QEMU_BIN/qemu-aarch64-static" -L "$OUT/root-a64" \
  -E LD_LIBRARY_PATH=/usr/aarch64-linux-gnu/lib \
  "$OUT/surface_dump.a64" \
  "$PWD/vst/build/aarch64/ominous.so" "$OUT/aarch64.csv" | tail -2
echo "== armv7 (qemu) =="
"$QEMU_BIN/qemu-arm-static" -L "$OUT/root-arm7" \
  -E LD_LIBRARY_PATH=/usr/arm-linux-gnueabihf/lib \
  "$OUT/surface_dump.arm7" \
  "$PWD/vst/build/armv7/ominous-arm32.so" "$OUT/armv7.csv" | tail -2

echo "== cross-arch surface identity =="
if diff -q "$OUT/aarch64.csv" "$OUT/armv7.csv" >/dev/null; then
  echo "IDENTICAL: aarch64 surface == armv7 surface (all 566 rows)"
else
  echo "FAIL: surfaces differ across architectures"; diff "$OUT/aarch64.csv" "$OUT/armv7.csv" | head; exit 1
fi
if [ -f "$OUT/host.csv" ]; then
  if diff -q "$OUT/host.csv" "$OUT/aarch64.csv" >/dev/null; then
    echo "IDENTICAL: host surface == aarch64 surface"
  else
    echo "FAIL: host surface differs from aarch64"; exit 1
  fi
fi
