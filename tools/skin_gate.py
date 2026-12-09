#!/usr/bin/env python3
"""TETRA skin gate — independent checks over face/controls.json + the built
skin in face/Plugin Skins (run after face/build_skin.py).

Checks: (1) coverage — every frozen param has exactly one primary control,
every control param exists in the frozen surface; (2) overlap census —
no two controls on the same tab/sub-page overlap >6px in both axes;
(3) Q-Links — 18 pages x 16, unique per page, all on-page, reading order;
(4) gates — qlinkBoundsData zeroed everywhere, Focus outline zeroed,
no Generic Knob Overlay / Show Overlay strings, frame counts == true
strip frames for every filmstrip def; (5) browser tile is the true
centre crop of the MAIN composite; (6) tab count/names per DESIGN.md.
Exit 1 on any failure.
"""
import json, os, sys
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FACE = os.path.join(ROOT, "face"); SKIN = os.path.join(FACE, "Plugin Skins")
C = json.load(open(os.path.join(FACE, "controls.json")))
PI = json.load(open(os.path.join(ROOT, "design", "params_index.json")))
TUI = json.load(open(os.path.join(SKIN, "TUI.json")))
QL = json.load(open(os.path.join(SKIN, "Q-Links.json")))
fails = []

# (1) coverage
prim = [c for c in C["controls"] if not c["dup"]]
if sorted(c["param"] for c in prim) != list(range(566)): fails.append("primary coverage != 0..565 exactly once")
if len(prim) != 566: fails.append("primaries = %d" % len(prim))
for c in C["controls"]:
    if c["param"] not in {v["index"] for v in PI.values()}: fails.append("param not in surface: %s" % c["key"])

# (2) overlap census
pages = {}
for c in C["controls"]: pages.setdefault((c["tab"], c["sub"]), []).append(c)
coll = 0
for k, cs in pages.items():
    for i in range(len(cs)):
        for j in range(i + 1, len(cs)):
            a, b = cs[i]["bounds"], cs[j]["bounds"]
            ox = min(a[0] + a[2], b[0] + b[2]) - max(a[0], b[0])
            oy = min(a[1] + a[3], b[1] + b[3]) - max(a[1], b[1])
            if ox > 6 and oy > 6:
                coll += 1; fails.append("OVERLAP %s %s x %s (%dx%d)" % (k, cs[i]["key"], cs[j]["key"], ox, oy))
            if a[0] < 0 or a[1] < 0 or a[0] + a[2] > 1280 or a[1] + a[3] > 628:
                fails.append("EDGE %s %s" % (k, cs[i]["key"]))
print("overlap census: %d collisions over %d pages" % (coll, len(pages)))

# (3) Q-Links
qm = {(q["Tab"], q["SubTab"]): q["Q-Links"] for q in QL["Screen Mode Q-Links"]["map"]}
TAB_ORDER = ["MAIN", "ORB", "LAYER", "OSC", "FILTER", "ENV", "MOD", "QUAD", "FX", "ARP", "STACK", "MIXER", "BROWSE"]
npages = 0
for (tab, sub), cs in pages.items():
    ti = TAB_ORDER.index(tab) + 1
    q = qm.get((ti, sub + 1))
    if q is None: fails.append("no Q page for %s/%d" % (tab, sub)); continue
    npages += 1
    vals = [q["Q-Link %d" % (i + 1)] for i in range(16)]
    if len(set(vals)) != 16: fails.append("Q dup on %s/%d" % (tab, sub))
    onpage = {c["param"] for c in cs}
    if any(v not in onpage for v in vals): fails.append("Q off-page param on %s/%d" % (tab, sub))
    ordered = sorted(cs, key=lambda c: (c["bounds"][1] + c["bounds"][3] / 2, c["bounds"][0] + c["bounds"][2] / 2))
    if vals != [c["param"] for c in ordered[:16]]:
        fails.append("Q not in reading order on %s/%d" % (tab, sub))
print("Q-Link pages checked:", npages)

# (4) TUI gates
defs = {d["key"]: d["value"] for d in TUI["pageData"]["componentDefinitions"]["localComponentDefinitions"]}
for t in TUI["pageData"]["tabs"]:
    if t["qlinkBoundsData"] != ["0 0 0 0"]: fails.append("qlinkBoundsData not zeroed: %s" % t["tabName"])
raw = open(os.path.join(SKIN, "TUI.json")).read()
for bad in ("Generic Knob", "Show Overlay", "GenericKnob"):
    if bad in raw: fails.append("overlay string present: %s" % bad)
frames_checked = 0
for k, v in defs.items():
    for c in v.get("componentsData", []):
        cd = c["componentData"]
        if cd["type"] == "Focus":
            if cd["data"]["outlineThickness"] != 0.0 or cd["data"]["outlineColour"] != "00000000":
                fails.append("Focus not zeroed in %s" % k)
        if cd["type"] == "Knob" and cd["data"].get("knobType") == "FilmStrip":
            fn = cd["data"]["filmStrip"]; im = Image.open(os.path.join(SKIN, fn))
            w = int(c["bounds"]["bounds"].split()[2]); h = int(c["bounds"]["bounds"].split()[3])
            if im.size[0] != w or im.size[1] != h * cd["data"]["numFrames"]:
                fails.append("FRAME MISMATCH %s: strip %s is %s, def says %d frames of %dx%d"
                             % (k, fn, im.size, cd["data"]["numFrames"], w, h))
            frames_checked += 1
print("filmstrip defs frame-checked:", frames_checked)

# (5) tile = true centre crop of MAIN composite
tile = Image.open(os.path.join(SKIN, "browser_images", "soundsmode.png")).convert("RGB")
main = Image.open(os.path.join(FACE, "composites", "tetra-main.png")).convert("RGB")
crop = main.crop((505, 259, 775, 369))
import numpy as np
d = float(np.abs(np.asarray(tile, float) - np.asarray(crop, float)).mean())
if tile.size != (270, 110) or d != 0.0: fails.append("tile mismatch: size %s mean|delta| %s" % (tile.size, d))
print("tile mean |delta| vs MAIN centre crop:", d)

# (6) tabs
names = []
for t in TUI["pageData"]["tabs"]:
    if t["tabName"] not in names: names.append(t["tabName"])
if names != TAB_ORDER: fails.append("tab names/order: %s" % names)
print("tabs:", len(TUI["pageData"]["tabs"]), "entries,", len(names), "unique:", names)

if fails:
    print("\nFAIL (%d):" % len(fails)); [print(" -", f) for f in fails[:40]]; sys.exit(1)
print("\nSKIN GATE: PASS")
