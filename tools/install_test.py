#!/usr/bin/env python3
"""Ominous MPC install test — the family MPC_INSTALL_TEST pattern (mpc-vst-plugins
tools/test_catalog.py InstallerTest), run for BOTH architectures.

For each arch: package the built .so with tools/release.py (the skin
folder is foundation scaffolding — version.xml + a placeholder TUI.json;
the real 13-tab face is Phase 3), run the generated install.sh against a
scratch MPC.settings with MPC_INSTALL_TEST=1, TWICE (fresh + upgrade),
and assert the settings afterwards hold EXACTLY ONE plugin entry whose
file is the installed ominous.so and EXACTLY ONE whose uid is QDRA's
(51445241) — and that they are the same entry.

Usage: tools/install_test.py [aarch64|armv7|all]   (default all)
Requires ./build.sh universal (and host not needed).
"""
import os
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MPC_VST = os.environ.get("MPC_VST", os.path.expanduser(
    "~/workspace/open-mpc-restored/mpc-vst-plugins"))
SKIN_NAME = "AC3 Technologies - VST - Ominous MPC"
UID_HEX = "51445241"  # 'QDRA'

SETTINGS_XML = """<PROPERTIES>
  <VALUE name="SynthContentLocations" val="/sdcard/Synths"/>
  <VALUE name="pluginList-arm">
    <KNOWNPLUGINS>
      <PLUGIN name="Other" format="VST" manufacturer="x" version="1.0" file="/sdcard/vst/other.so" uid="6f746872" isInstrument="1"/>
    </KNOWNPLUGINS>
  </VALUE>
  <VALUE name="pluginList-arm-64bit">
    <KNOWNPLUGINS>
      <PLUGIN name="Other" format="VST" manufacturer="x" version="1.0" file="/sdcard/vst/other.so" uid="6f746872" isInstrument="1"/>
    </KNOWNPLUGINS>
  </VALUE>
</PROPERTIES>
"""

# foundation scaffold skin: the real face is Phase 3; the installer's
# contract only needs version.xml + Plugin Skins/TUI.json to exist.
VERSION_XML = """<?xml version='1.0' encoding='utf-8'?>
<plugincontent version="1.0">
\t<identifier>AC3 Technologies.vst.ominous</identifier>
\t<version>1.0.0.0</version>
</plugincontent>
"""
TUI_JSON = '{\n "foundation": "scaffold skin for install testing only; the Ominous MPC face is Phase 3"\n}\n'


def run(cmd, **kw):
    r = subprocess.run(cmd, capture_output=True, text=True, **kw)
    if r.returncode != 0:
        print("FAILED:", " ".join(cmd))
        print(r.stdout[-3000:])
        print(r.stderr[-3000:])
        sys.exit(1)
    return r


def package(arch, so_src, work):
    # pluginlist entry from the real vst.json (custom_skin route still
    # writes build/pluginlist-entry.xml)
    run([sys.executable, os.path.join(MPC_VST, "tools", "gen_vst.py"),
         os.path.join(ROOT, "vst", "vst.json")], cwd=ROOT)
    entry = os.path.join(ROOT, "vst", "build", "pluginlist-entry.xml")
    skin = os.path.join(work, "skin", SKIN_NAME)
    os.makedirs(os.path.join(skin, "Plugin Skins"))
    open(os.path.join(skin, "version.xml"), "w").write(VERSION_XML)
    open(os.path.join(skin, "Plugin Skins", "TUI.json"), "w").write(TUI_JSON)
    # release.py requires the entry's file= basename == the --so basename:
    # stage this arch's binary under the canonical name ominous.so
    so = os.path.join(work, "ominous.so")
    shutil.copy2(so_src, so)
    out = os.path.join(work, "dist")
    run([sys.executable, os.path.join(MPC_VST, "tools", "release.py"),
         "--so", so, "--skin", skin,
         "--entry", entry, "--version", "1.0.0",
         "--about", "Ominous MPC foundation build (Phase 1) — install-path test package.",
         "-o", out], cwd=ROOT)
    zips = [f for f in os.listdir(out) if f.endswith(".zip")]
    assert len(zips) == 1, zips
    return os.path.join(out, zips[0])


def entries(settings_path):
    root = ET.parse(settings_path).getroot()
    return [(e.get("name"), e.get("file"), e.get("uid")) for e in root.iter("PLUGIN")]


def install_once(top, synths, settings, legacy):
    env = dict(os.environ, MPC_INSTALL_TEST="1", MPC_SETTINGS=settings,
               MPC_LEGACY_ROOT=legacy, MPC_TEST_LOG=os.path.join(legacy, "ctl.log"))
    return subprocess.run(["sh", os.path.join(top, "install.sh"), "-y", "-t", synths],
                          cwd=top, env=env, capture_output=True, text=True)


def check_arch(arch, so_src):
    print("== install test: %s ==" % arch)
    work = tempfile.mkdtemp(prefix="ominous-install-%s-" % arch)
    z = package(arch, so_src, work)
    pkg = os.path.join(work, "pkg")
    with zipfile.ZipFile(z) as zf:
        zf.extractall(pkg)
    top = os.path.join(pkg, os.listdir(pkg)[0])
    synths = os.path.join(work, "device", "Synths")
    legacy = os.path.join(work, "device", "root")
    os.makedirs(os.path.join(legacy, "sdcard", "vst"))
    settings = os.path.join(work, "MPC.settings")
    open(settings, "w").write(SETTINGS_XML)
    for trial in (1, 2):  # fresh install, then upgrade-in-place
        r = install_once(top, synths, settings, legacy)
        assert r.returncode == 0, "install.sh trial %d failed:\n%s\n%s" % (trial, r.stdout, r.stderr)
        es = entries(settings)
        by_file = [e for e in es if e[1] and e[1].endswith("/%s/ominous.so" % SKIN_NAME)]
        by_uid = [e for e in es if e[2] == UID_HEX]
        assert len(by_file) == 1, "trial %d: %d entries by file: %s" % (trial, len(by_file), es)
        assert len(by_uid) == 1, "trial %d: %d entries by uid: %s" % (trial, len(by_uid), es)
        assert by_file[0] == by_uid[0], "file/uid entries differ: %s" % (es,)
        assert by_file[0][0] == "Ominous MPC", by_file
        folder = os.path.join(synths, SKIN_NAME)
        for f in ("ominous.so", "plugin-meta.xml", "version.xml",
                  os.path.join("Plugin Skins", "TUI.json")):
            assert os.path.exists(os.path.join(folder, f)), "missing installed " + f
        print("  trial %d: exactly ONE entry by file and by uid %s -> %s"
              % (trial, UID_HEX, by_file[0][1]))
    print("  OK (%s): %s" % (arch, os.path.basename(z)))
    shutil.rmtree(work, ignore_errors=True)


def main():
    which = sys.argv[1] if len(sys.argv) > 1 else "all"
    if which in ("aarch64", "all"):
        check_arch("aarch64", os.path.join(ROOT, "vst", "build", "aarch64", "ominous.so"))
    if which in ("armv7", "all"):
        check_arch("armv7", os.path.join(ROOT, "vst", "build", "armv7", "ominous-arm32.so"))
    print("INSTALL TESTS PASSED")


if __name__ == "__main__":
    main()
