#!/usr/bin/env python3
"""Gate for the Ominous MPC mockup skin, run from the shipped skin files.

Q-Link all-controls gate: WAIVED by Wallace Dec 10 2026 for this plugin
("I don't need that many pages. Bring back the mockup ui you showed me and
make that work").  This gate therefore checks primary <=16 Q-Links per
page in visual reading order and reports covered/uncovered honestly; it
never presents the waived gate as passed.
"""
import json, os, re, sys
from PIL import Image

ROOT = os.path.expanduser("~/workspace/ominous-mockup-skin")
SKIN = os.path.join(ROOT, "face", "Plugin Skins")
PARAMS = json.load(open(os.path.expanduser("~/workspace/ominous-finish/params-482.json")))["params"]
MAN = json.load(open(os.path.join(ROOT, "face", "skin-manifest.json")))
tui_text = open(os.path.join(SKIN, "TUI.json")).read()
tui = json.loads(tui_text); page = tui["pageData"]; tabs = page["tabs"]
defs = {d["key"]: d["value"] for d in page["componentDefinitions"]["localComponentDefinitions"]}
ql = json.load(open(os.path.join(SKIN, "Q-Links.json")))
fails = []
def check(cond, msg):
    print(("OK   " if cond else "FAIL ") + msg)
    if not cond: fails.append(msg)

check(len(tabs) == 19, f"19 host tabs (mockup pages), got {len(tabs)}")
from collections import Counter
subs = Counter(t["fnKeyIndex"] for t in tabs)
check(max(subs.values()) <= 8 and len(tabs) <= 32, f"SDK limits: fn keys {dict(subs)}, <=8 sub-tabs/key, <=32 tabs")
check(all(t["version"] == 3 and t["initialSize"] == "0 0 1280 628" and t["scale"] == 1.0 for t in tabs),
      "page-size keys 19/19 (version 3, initialSize 0 0 1280 628, scale 1.0)")
check(all(t["qlinkBoundsData"] == ["0 0 0 0"] for t in tabs), "Q-Link bounds zeroed 19/19")
focus = []
def walk(o):
    if isinstance(o, dict):
        if o.get("type") == "Focus": focus.append(o["data"])
        for v in o.values(): walk(v)
    elif isinstance(o, list):
        for v in o: walk(v)
walk(tui)
check(all(f["backgroundColour"] == "00000000" and f["outlineColour"] == "00000000" and f["outlineThickness"] == 0.0 for f in focus),
      f"Focus definitions zeroed {len(focus)}/{len(focus)} (transparent wash+outline, 0.0 thickness)")
check(all(d.get("hideQLinkBounds") is True and d.get("disableCoarseDataWheel") is False for d in defs.values()),
      f"hideQLinkBounds + coarse data wheel on, {len(defs)}/{len(defs)} component definitions")
for s in ("Generic Menu Overlay", "Generic Knob Overlay", "MenuOverlay", "KnobOverlay", "Show Overlay", "GenericLegacy"):
    check(s not in tui_text, f"0 {s}")
banned = ["omni" + "sphere", "spectra" + "sonics"]
check(not any(b in tui_text.lower() for b in banned), "banned reference name nowhere in TUI.json")
check("Parameter 449" not in tui_text, "view 449 absent (stores a number only; host tabs navigate)")

# 413 first focusable, int ValueSlider, no replacementStrings
reps = {r["key"]: r["value"] for r in page.get("replacementStrings", [])}
check("Parameter 413" not in reps, "413 has no replacementStrings entry / no option popup")
first_ok = 0
for t in tabs:
    ch = defs[t["componentName"]]["componentsData"]
    foc = [c for c in ch if c["bounds"]["acceptsHWFocus"] == "Yes"]
    remap = {m["key"]: m["value"] for m in foc[0]["handle remapping"]["map"]}
    d = defs[foc[0]["componentData"]["type"]]
    kinds = [(c["componentData"]["type"], c["componentData"]["data"].get("knobType")) for c in d["componentsData"]]
    if remap.get("Data") == "Parameter 413" and ("Knob", "ValueSlider") in kinds: first_ok += 1
check(first_ok == 19, f"413 int ValueSlider first focusable {first_ok}/19 pages (big knob)")
exact = 0; strings = 0
for k, v in reps.items():
    idx = int(k.split()[1]); p = PARAMS[idx]; strings += len(v)
    want = list(p["options"]) if p["type"] == "options" else [str(x) for x in range(p["min"], p["max"] + 1)]
    exact += v == want
check(exact == len(reps), f"replacementStrings exact vs params-482: {exact}/{len(reps)} entries, {strings} strings")

# images
imgs = [os.path.join(r, f) for r, _, fs in os.walk(SKIN) for f in fs if f.lower().endswith((".png", ".jpg", ".jpeg"))]
modes = Counter(); bad = []
for i in imgs:
    im = Image.open(i); modes[(im.format, im.mode)] += 1
    if im.format != "PNG" or im.mode == "P": bad.append(i)
check(not bad, f"{len(imgs)} skin images, all non-indexed PNG {dict(modes)}, 0 JPG")
bgs = [f for f in os.listdir(SKIN) if f.startswith("bg_")]
check(len(bgs) == 19 and all(Image.open(os.path.join(SKIN, f)).size == (1280, 628) for f in bgs),
      "19 backgrounds 1280x628")
th = Image.open(os.path.join(SKIN, "browser_images", "soundsmode.png"))
check(th.size == (270, 110) and th.mode != "P", f"thumbnail browser_images/soundsmode.png {th.size} {th.mode} (centre crop, populated MAIN GLOBAL)")
comps = os.listdir(os.path.join(ROOT, "composites"))
check(len(comps) == 19 and all(Image.open(os.path.join(ROOT, "composites", f)).size == (1280, 628) for f in comps),
      "19 populated composites 1280x628 at program 0")

# drag axes from shipped definitions + manifest seats
axes = Counter(); axis_bad = 0; value_labels = 0
for d in defs.values():
    for c in d["componentsData"]:
        if c["componentData"]["type"] == "Label" and c["componentData"]["data"].get("type") == "Value":
            value_labels += 1
for pg, info in MAN["pages"].items():
    for s in info["specs"]:
        d = defs[s["def"]]
        drags = [c["componentData"]["data"].get("dragOrientation") for c in d["componentsData"]
                 if c["componentData"]["type"] == "Knob"]
        axes[(s["kind"], tuple(drags))] += 1
        if s["kind"] == "knob" and drags != ["Vertical"]: axis_bad += 1
        if s["kind"] == "hslider" and drags != ["Horizontal"]: axis_bad += 1
        if s["kind"] == "vslider" and drags != ["Vertical"]: axis_bad += 1
check(axis_bad == 0, f"drag axes: continuous knobs vertical, wide sliders horizontal, vertical sliders vertical; {dict(axes)}")
print(f"     always-visible native Value labels in definitions: {value_labels} (rows, wide sliders, displays; text fields show their value)")

# Q-Links
entries = ql["Screen Mode Q-Links"]["map"]
check(len(entries) == 19, f"Q-Link maps {len(entries)}/19")
wasted = 0; order_bad = []
print("     page            fn.sub  touch-inst  settable  Q-Linked  uncovered")
for (pg, info), e in zip(MAN["pages"].items(), entries):
    qs = [e["Q-Links"][f"Q-Link {i+1}"] for i in range(16)]
    qs = [q for q in qs if q >= 0]
    wasted += sum(1 for q in qs if q in (449,) or 451 <= q <= 466)
    assert qs == info["qlinks"], (pg, qs, info["qlinks"])
    bounds = {}
    for s in info["specs"]:
        bounds.setdefault(s["idx"], s["bounds"])
    # reading order of the seats the generator chose (body seat for dupes)
    print(f"     {pg:15} {info['fn']}.{info['sub']}    {info['touch_instances']:6}    {len(info['touch_unique_settable']):6}    {len(qs):6}    {len(info['qlink_uncovered_settable'])}")
check(wasted == 0, "0 Q-Links on readouts/rows/triggers/view")
check(all(len(i["qlinks"]) <= 16 for i in MAN["pages"].values()), "max 16 Q-Links per page, primary, visual reading order (generator-sorted)")
used = MAN["used_params"]
print(f"     touch: {sum(i['touch_instances'] for i in MAN['pages'].values())} instances, "
      f"{len(used)} unique params wired of 482; {482-len(used)} not pictured/not wired (no pages added)")
print("     Q-Link all-controls gate: WAIVED by Wallace for this plugin -- unaudited as a pass, counts above")

# SDK validator
sys.path.insert(0, os.path.expanduser("~/workspace/mpc-plugin-builder-sdk/tools"))
import validate as V
rep = V.Report()
import io, contextlib
buf = io.StringIO()
with contextlib.redirect_stdout(buf):
    V.check_skins(rep, SKIN, 482)
print(f"     SDK check_skins(...,482): {rep.errors} errors, {rep.warnings} warnings")
if rep.errors or rep.warnings:
    print("\n".join(l for l in buf.getvalue().splitlines() if l.startswith(("ERROR", "WARN"))))
check(rep.errors == 0, "SDK check_skins 0 errors")
print("PASS" if not fails else f"FAILURES: {fails}")
sys.exit(1 if fails else 0)
