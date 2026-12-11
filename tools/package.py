#!/usr/bin/env python3
"""Ominous MPC v1.1.0 universal packager (Dec 10, 2026 finish).

Produces BOTH install forms from one universal folder (Gen 2 arm64 +
Gen 1 arm32, uid QDRA):
  Ominous-MPC-1.0.0-mpc.zip     installer (install.sh, SHA256SUMS, ...)
  Ominous-MPC-1.0.0-folder.zip  copy-in, single plugin folder at zip root
plus .sha256 sidecars. Built on the family mpc-vst-plugins release.py,
then universalised the shipped EQ4 way (file32+file64 plugin.json,
"arch": "universal", installer picks the binary by uname -m).

Skin tree (default ~/workspace/ominous-finish/skin) may be either the
plugin folder itself (Plugin Skins/ inside), a parent holding
"AC3 Technologies - VST - Ominous MPC/", or a bare Plugin Skins folder.

Gates asserted here: browser thumbnail 270x110 non-palette PNG, every
skin image non-indexed PNG, no Generic Menu Overlay, uiversion <=
0.1.0.0 when present, licence names Ominous MPC / AC3 Technologies,
version stamps agree (1.0.0 / 1.0.0.0), bank = 220 .wtb + 897 .wav,
both binaries present, user presets kept (USER_DATA=Presets; the
package ships no Presets/, so an earlier install's Presets/ wins whole).
"""
import argparse, hashlib, json, os, re, shutil, stat, struct, subprocess, sys, tempfile, zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
FINISH = os.path.dirname(HERE)
VERSION = "1.1.0"
NAME = "Ominous MPC"
FOLDER = "AC3 Technologies - VST - Ominous MPC"
MPC_VST = os.environ.get("MPC_VST", os.path.expanduser("~/workspace/open-mpc-restored/mpc-vst-plugins"))
ABOUT = ("Ominous MPC by AC3 Technologies — an original 4-layer synthesis instrument: "
         "638 wavetables, sampled and granular soundsources, FM, dual filters (36 models), "
         "48-slot mod matrix, Orb and Quadzone, arp, stack/live, 36 FX, 1,100 trap presets in "
         "10 categories, universal Gen 1 + Gen 2 MPC")

def die(m): raise SystemExit("PACKAGE GATE FAIL: " + m)

def png_info(path):
    d = open(path, "rb").read(33)
    if d[:8] != b"\x89PNG\r\n\x1a\n" or d[12:16] != b"IHDR": return None
    w, h = struct.unpack(">II", d[16:24]); depth, colour = d[24], d[25]
    return w, h, depth, colour  # colour 3 = palette/indexed

def find_skin(skin):
    skin = os.path.expanduser(skin)
    for cand in (os.path.join(skin, FOLDER), skin):
        if os.path.isdir(os.path.join(cand, "Plugin Skins")): return cand, os.path.join(cand, "Plugin Skins")
    if os.path.isfile(os.path.join(skin, "TUI.json")): return None, skin
    die(f"no Plugin Skins/ or TUI.json under {skin}")

def skin_gates(skins):
    thumb = os.path.join(skins, "browser_images", "soundsmode.png")
    if not os.path.isfile(thumb): die("missing Plugin Skins/browser_images/soundsmode.png")
    info = png_info(thumb)
    if not info or info[:2] != (270, 110) or info[3] == 3: die(f"thumbnail must be 270x110 non-palette PNG, got {info}")
    imgs = []
    for root, _, files in os.walk(skins):
        for f in files:
            p = os.path.join(root, f); rel = os.path.relpath(p, skins)
            if f.lower().endswith((".jpg", ".jpeg")): die(f"JPG skin image {rel}")
            if f.lower().endswith(".png"):
                i = png_info(p)
                if not i or i[3] == 3: die(f"skin image not non-indexed PNG: {rel} {i}")
                imgs.append((rel, i))
            if f.lower().endswith(".json"):
                t = open(p, errors="replace").read()
                if "Generic Menu Overlay" in t: die(f"Generic Menu Overlay in {rel}")
                for m in re.finditer(r'"?uiversion"?\s*[:=]\s*"?([0-9.]+)', t):
                    v = tuple(int(x) for x in m.group(1).split(".") if x != "")
                    if (v + (0, 0, 0, 0))[:4] > (0, 1, 0, 0): die(f"uiversion {m.group(1)} in {rel} > 0.1.0.0")
    if not os.path.isfile(os.path.join(skins, "TUI.json")): die("missing TUI.json")
    print(f"skin gates: thumbnail 270x110, {len(imgs)} non-indexed PNGs, 0 generic menu overlays")
    return imgs

def walk(root):
    for r, ds, fs in os.walk(root):
        ds.sort()
        for f in sorted(fs): yield os.path.join(r, f)

def rezip(root, arc_prefix, zpath):
    with zipfile.ZipFile(zpath, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as z:
        for p in walk(root):
            arc = os.path.join(arc_prefix, os.path.relpath(p, root)) if arc_prefix else os.path.relpath(p, root)
            info = zipfile.ZipInfo(arc, date_time=(2026, 12, 10, 0, 0, 0))
            info.create_system = 3; info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = (stat.S_IFREG | (0o755 if os.stat(p).st_mode & stat.S_IXUSR else 0o644)) << 16
            with open(p, "rb") as f: z.writestr(info, f.read())

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--skin", default=os.path.join(FINISH, "skin"))
    ap.add_argument("--repo", default=os.path.join(FINISH, "engine-repo"))
    ap.add_argument("--bank", default=os.path.expanduser("~/workspace/tetra-library-data"),
                    help="bank dir holding wavetables/ + soundsources/")
    ap.add_argument("-o", "--out", default=os.path.join(HERE, "dist"))
    ap.add_argument("--allow-placeholder", action="store_true",
                    help="test only: skip bank counts (output is NOT shippable)")
    a = ap.parse_args()
    repo = os.path.expanduser(a.repo)
    so64 = os.path.join(repo, "vst/build/aarch64/ominous.so")
    so32 = os.path.join(repo, "vst/build/armv7/ominous-arm32.so")
    for p in (so64, so32):
        if not os.path.isfile(p): die(f"missing binary {p} (run ./build.sh universal)")
    folder_src, skins = find_skin(a.skin)
    skin_gates(skins)
    licence = open(os.path.join(repo, "LICENSE")).read()
    if "Ominous MPC" not in licence or "AC3 Technologies" not in licence: die("licence identity")
    wt = [f for f in os.listdir(os.path.join(a.bank, "wavetables")) if f.endswith(".wtb")]
    wav = [p for p in walk(os.path.join(a.bank, "soundsources")) if p.endswith(".wav")]
    if not a.allow_placeholder and (len(wt), len(wav)) != (220, 897): die(f"bank counts {len(wt)} wtb / {len(wav)} wav")
    print(f"bank: {len(wt)} wavetables + {len(wav)} soundsources")

    work = tempfile.mkdtemp(prefix="ominous-mpc-pkg-")
    try:
        stage = os.path.join(work, FOLDER); os.makedirs(stage)
        shutil.copytree(skins, os.path.join(stage, "Plugin Skins"))
        # any non-skin folder extras the skin worker staged (not binaries/json we own)
        if folder_src:
            for f in os.listdir(folder_src):
                if f in ("Plugin Skins", "version.xml", "plugin.json", "plugin-meta.xml",
                         "mpc-plugin.json", "LICENSE", "engine", "Presets") or f.endswith(".so"): continue
                src = os.path.join(folder_src, f)
                shutil.copytree(src, os.path.join(stage, f)) if os.path.isdir(src) else shutil.copy2(src, stage)
        open(os.path.join(stage, "version.xml"), "w").write(
            "<?xml version='1.0' encoding='utf-8'?>\n<plugincontent version=\"1.0\">\n"
            "\t<identifier>AC3 Technologies.vst.ominous-mpc</identifier>\n"
            f"\t<version>{VERSION}.0</version>\n</plugincontent>\n")
        shutil.copy2(os.path.join(repo, "LICENSE"), os.path.join(stage, "LICENSE"))
        shutil.copytree(os.path.join(a.bank, "wavetables"), os.path.join(stage, "engine/wavetables"))
        shutil.copytree(os.path.join(a.bank, "soundsources"), os.path.join(stage, "engine/soundsources"))
        stray = os.path.join(stage, "engine/soundsources/index.json")
        if os.path.exists(stray): os.remove(stray)  # not in the generated index

        subprocess.run([sys.executable, os.path.join(MPC_VST, "tools/gen_vst.py"),
                        os.path.join(repo, "vst/vst.json")], cwd=repo, check=True, capture_output=True)
        entry = open(os.path.join(repo, "vst/build/pluginlist-entry.xml")).read()
        entry = re.sub(r'version="[^"]*"', f'version="{VERSION}"', entry, count=1)
        assert 'name="Ominous MPC"' in entry and 'uid="51445241"' in entry, entry
        entry_path = os.path.join(work, "entry.xml"); open(entry_path, "w").write(entry)
        dist0 = os.path.join(work, "dist0")
        subprocess.run([sys.executable, os.path.join(MPC_VST, "tools/release.py"),
                        "--so", so64, "--skin", stage, "--entry", entry_path,
                        "--version", VERSION, "--about", ABOUT, "--id", "ominous-mpc",
                        "--repo", "kuhlenbergtv/Ominous-MPC", "--license", "MIT",
                        "--user-data", "Presets", "-o", dist0], check=True)
        z0 = os.path.join(dist0, os.listdir(dist0)[0])
        root = os.path.join(work, "pkg")
        with zipfile.ZipFile(z0) as z: z.extractall(root)
        top = os.listdir(root)[0]; root = os.path.join(root, top)
        pdir = os.path.join(root, "portable", FOLDER)
        shutil.copy2(so32, os.path.join(pdir, "ominous-arm32.so"))

        pj = json.load(open(os.path.join(pdir, "plugin.json")))
        pj["file32"] = "ominous-arm32.so"; pj["file64"] = "ominous.so"
        json.dump(pj, open(os.path.join(pdir, "plugin.json"), "w"), indent=2)
        for mp in (os.path.join(root, "mpc-plugin.json"), os.path.join(pdir, "mpc-plugin.json")):
            m = json.load(open(mp)); m["arch"] = "universal"
            json.dump(m, open(mp, "w"), indent=2)
        # universal installer (shipped EQ4 pattern): pick by device, not package
        ip = os.path.join(root, "install.sh"); s = open(ip).read()
        old = 'case "$PKG_ARCH" in aarch64) LISTKEY=pluginList-arm-64bit ;; *) LISTKEY=pluginList-arm ;; esac'
        assert old in s; s = s.replace(old,
            'if [ "$PKG_ARCH" = universal ]; then case "$(uname -m)" in aarch64) DEV_ARCH=aarch64 ;; armv7*) DEV_ARCH=armv7 ;; *) DEV_ARCH=aarch64 ;; esac\n'
            'else DEV_ARCH=$PKG_ARCH; fi\n'
            'case "$DEV_ARCH" in aarch64) LISTKEY=pluginList-arm-64bit ;; *) LISTKEY=pluginList-arm ;; esac')
        old = 'case "$PKG_ARCH:$(uname -m)" in'
        assert old in s; s = s.replace(old, 'case "$DEV_ARCH:$(uname -m)" in')
        s = s.replace('die "this build is for $PKG_ARCH devices', 'die "this build is for $DEV_ARCH devices')
        anchor = 'cp -a "portable/$SKIN" "$STAGE"\n'
        assert anchor in s; s = s.replace(anchor, anchor +
            'if [ -f "$STAGE/ominous-arm32.so" ]; then  # universal: the registered .so is this device\'s build\n'
            '    if [ "$DEV_ARCH" = armv7 ]; then mv "$STAGE/ominous-arm32.so" "$STAGE/$SO"; else rm -f "$STAGE/ominous-arm32.so"; fi\nfi\n', 1)
        open(ip, "w", newline="\n").write(s); os.chmod(ip, 0o755)
        md = os.path.join(root, "INSTALL.md"); t = open(md).read()
        t = re.sub(r"- A Gen2 MPC OS standalone device[^\n]*\n[^\n]*-mpc-armv7\.zip[^\n]*\n",
                   "- An MPC OS standalone device, Gen 1 (32-bit ARM) or Gen 2 (aarch64): this is a universal package, "
                   "one folder serving both, and the installer picks this device's build.\n", t)
        open(md, "w").write(t)
        # regen MODES + SHA256SUMS over the universal tree
        modes = [f"x\t{os.path.relpath(p, pdir)}" for p in walk(pdir) if os.stat(p).st_mode & stat.S_IXUSR]
        open(os.path.join(root, "MODES"), "w", newline="\n").write("\n".join(modes) + ("\n" if modes else ""))
        sums = []
        for p in walk(root):
            if os.path.basename(p) == "SHA256SUMS": continue
            sums.append(f"{hashlib.sha256(open(p,'rb').read()).hexdigest()}  {os.path.relpath(p, root)}")
        open(os.path.join(root, "SHA256SUMS"), "w").write("\n".join(sums) + "\n")

        os.makedirs(a.out, exist_ok=True)
        tag = "Ominous-MPC-v" + VERSION + ("-PLACEHOLDER" if a.allow_placeholder else "")
        z_inst = os.path.join(a.out, tag + "-mpc.zip"); z_fold = os.path.join(a.out, tag + "-folder.zip")
        rezip(root, top, z_inst)
        rezip(pdir, FOLDER, z_fold)
        for z in (z_inst, z_fold):
            h = hashlib.sha256(open(z, "rb").read()).hexdigest()
            open(z + ".sha256", "w").write(f"{h}  {os.path.basename(z)}\n")
            print(f"{z} ({os.path.getsize(z)/1e6:.1f} MB) sha256 {h}")
        # verify both forms
        with zipfile.ZipFile(z_fold) as z:
            names = z.namelist()
            assert {n.split('/')[0] for n in names} == {FOLDER}, "folder zip root"
            for need in ("ominous.so", "ominous-arm32.so", "plugin.json", "plugin-meta.xml",
                         "version.xml", "LICENSE", "Plugin Skins/browser_images/soundsmode.png"):
                assert f"{FOLDER}/{need}" in names, need
            lic = z.read(f"{FOLDER}/LICENSE").decode(); assert "Ominous MPC" in lic
            pj = json.loads(z.read(f"{FOLDER}/plugin.json"))
            assert pj["version"] == VERSION and pj["file32"] == "ominous-arm32.so" and pj["uid"] == "0x51445241"
            print(f"folder zip verified: {len(names)} files, single root {FOLDER!r}")
    finally:
        shutil.rmtree(work, ignore_errors=True)

if __name__ == "__main__": main()
