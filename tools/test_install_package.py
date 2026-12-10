#!/usr/bin/env python3
"""MPC_INSTALL_TEST for an Ominous MPC installer zip: fresh + upgrade,
user presets survive, one settings entry by file and uid, both arch paths
(fake uname). Usage: test_install.py <installer.zip>"""
import os, shutil, subprocess, sys, tempfile, zipfile
import xml.etree.ElementTree as ET
FOLDER = "AC3 Technologies - VST - Ominous MPC"
SETTINGS = """<PROPERTIES>
  <VALUE name="SynthContentLocations" val="/sdcard/Synths"/>
  <VALUE name="pluginList-arm"><KNOWNPLUGINS>
      <PLUGIN name="Other" format="VST" manufacturer="x" version="1.0" file="/sdcard/vst/other.so" uid="6f746872" isInstrument="1"/>
  </KNOWNPLUGINS></VALUE>
  <VALUE name="pluginList-arm-64bit"><KNOWNPLUGINS>
      <PLUGIN name="Other" format="VST" manufacturer="x" version="1.0" file="/sdcard/vst/other.so" uid="6f746872" isInstrument="1"/>
  </KNOWNPLUGINS></VALUE>
</PROPERTIES>
"""
z = sys.argv[1]
for arch, machine, elf in (("aarch64", "aarch64", 183), ("armv7", "armv7l", 40)):
    work = tempfile.mkdtemp(prefix=f"ominous-inst-{arch}-")
    with zipfile.ZipFile(z) as zf: zf.extractall(work + "/pkg")
    top = os.path.join(work, "pkg", os.listdir(work + "/pkg")[0])
    fake = os.path.join(work, "bin"); os.makedirs(fake)
    open(fake + "/uname", "w").write(f"#!/bin/sh\necho {machine}\n"); os.chmod(fake + "/uname", 0o755)
    synths, legacy = work + "/Synths", work + "/root"; os.makedirs(legacy + "/sdcard/vst")
    settings = work + "/MPC.settings"; open(settings, "w").write(SETTINGS)
    env = dict(os.environ, MPC_INSTALL_TEST="1", MPC_SETTINGS=settings, MPC_LEGACY_ROOT=legacy,
               MPC_TEST_LOG=work + "/ctl.log", PATH=fake + ":" + os.environ["PATH"])
    for trial in (1, 2):
        r = subprocess.run(["sh", top + "/install.sh", "-y", "-t", synths], cwd=top, env=env,
                           capture_output=True, text=True)
        assert r.returncode == 0, f"{arch} trial {trial}:\n{r.stdout}\n{r.stderr}"
        folder = os.path.join(synths, FOLDER)
        if trial == 1:  # plant a user preset, upgrade must keep it
            os.makedirs(folder + "/Presets", exist_ok=True)
            open(folder + "/Presets/My Patch.xpl", "w").write("user")
        entries = [(e.get("name"), e.get("file"), e.get("uid"))
                   for e in ET.parse(settings).getroot().iter("PLUGIN")]
        by_file = [e for e in entries if e[1] and e[1].endswith(f"/{FOLDER}/ominous.so")]
        by_uid = [e for e in entries if e[2] == "51445241"]
        assert len(by_file) == 1 and by_file == by_uid and by_file[0][0] == "Ominous MPC", entries
        assert open(folder + "/Presets/My Patch.xpl").read() == "user", "user preset lost"
        d = open(folder + "/ominous.so", "rb").read(20)
        assert int.from_bytes(d[18:20], "little") == elf, f"{arch}: wrong binary installed"
        for f in ("plugin-meta.xml", "version.xml", "LICENSE", "Plugin Skins/TUI.json",
                  "Plugin Skins/browser_images/soundsmode.png"):
            assert os.path.exists(os.path.join(folder, f)), f
    print(f"{arch}: fresh+upgrade OK, one entry by file/uid, user preset kept, correct binary")
    shutil.rmtree(work, ignore_errors=True)
print("INSTALL TESTS PASSED")
