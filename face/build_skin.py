#!/usr/bin/env python3
"""Ominous MPC working skin on Wallace's approved 19-page mockup.

Wallace, Dec 10 2026: "No. I don't need that many pages. Bring back the
mockup ui you showed me and make that work".  The 19 mockup pages in
~/workspace/ominous-omnisphere3 are the layout exactly (pages, seats,
header, browser column, look).  Every pictured wireable control works by
touch; Q-Links are the primary <=16 per page in visual reading order.
The all-controls Q-Link gate is WAIVED by Wallace for this plugin -- this
skin does not pass it and does not claim to.  No pages were added for the
params the mockup does not picture.

In-face tab strips / zoom icons / tiles cannot switch host tabs (view 449
stores a number only), so they do not ship as dead buttons: those seats
are re-rendered as print (page identity / status text, no button boxes)
or blanked, and navigation is the host function keys / sub-tabs.

Inputs (read only): mockup composites + controls.json, params-482.json,
and the engine program-0 surface dump (proof/shim/surface-after.txt) for
populated composites at program 0 true values.
Outputs: face/Plugin Skins/, ../composites/, skin-manifest.json.
"""
import json, math, os, shutil, statistics
from PIL import Image, ImageDraw, ImageFont

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # repo root
MOCK = os.path.expanduser("~/workspace/ominous-omnisphere3")
SKIN = os.path.join(ROOT, "face", "Plugin Skins")
COMP = os.path.join(ROOT, "face", "composites")
FRAMES = 65
CYAN = (110, 205, 245); TXT = (238, 240, 245); DIM = (175, 178, 190)
DARKTXT = (24, 25, 32); ACCENT = (96, 196, 238)

PARAMS = json.load(open(os.path.expanduser("~/workspace/ominous-finish/params-482.json")))["params"]
# Live repo params win (sibling engine leg: 1100 presets, category list
# without Drums/SFX, directory span, any appended transpose).  Old file
# supplies only type/role metadata the vst file does not carry.
_vst = json.load(open(os.path.join(ROOT, "vst", "params.json")))["params"]
for _i, _v in enumerate(_vst):
    if _i < len(PARAMS) and PARAMS[_i]["key"] == _v["key"]:
        _p = PARAMS[_i]
    else:
        _p = {"index": _i, "key": _v["key"], "name": _v.get("name", _v["key"]),
              "type": "options" if _v.get("options") else
                      ("int" if _v.get("display") == "int" else "float"),
              "role": "settable", "default": _v.get("default", 0)}
        if _i < len(PARAMS): PARAMS[_i] = _p
        else: PARAMS.append(_p)
    _p["name"] = _v.get("name", _p["name"])
    if _v.get("options") is not None:
        _p["options"] = list(_v["options"]); _p["type"] = "options"
        _p["min"], _p["max"] = 0, len(_v["options"]) - 1
    else:
        _p.pop("options", None)
        if "min" in _v: _p["min"] = _v["min"]
        if "max" in _v: _p["max"] = _v["max"]
        if _v.get("display") == "int": _p["type"] = "int"
PARAMS = PARAMS[:len(_vst)]
BYKEY = {p["key"]: p for p in PARAMS}
CONTROLS = json.load(open(os.path.join(MOCK, "controls.json")))
SURF = {}
for _l in open(os.path.join(ROOT, "face", "surface.txt")).read().splitlines()[1:]:
    _f = _l.split("\t")
    if len(_f) >= 5:
        SURF[int(_f[0])] = (_f[3], float(_f[4]))

ALIAS = {"directory": "browser_directory", "patch_prev": "prev_patch",
         "patch_next": "next_patch", "quad_layer_select": "quad_select"}
for i in range(1, 13):
    ALIAS[f"browser_row_{i:02d}"] = f"browser_row_{i}"

# page key, mockup file, host tab name, fn key, sub, active main-tab print
PAGES = [
 ("main-global", "GLOBAL", 0, 0, "MAIN"), ("main-layers", "LAYERS", 0, 1, "MAIN"),
 ("orb", "ORB", 0, 2, "ORB"), ("quadzone", "QUAD", 0, 3, "MAIN"),
 ("layer-a", "LAYER A", 1, 0, "A"), ("layer-b", "LAYER B", 1, 1, "B"),
 ("layer-c", "LAYER C", 1, 2, "C"), ("layer-d", "LAYER D", 1, 3, "D"),
 ("osc-zoom", "OSC", 2, 0, "A"), ("filter-zoom", "FILTER", 2, 1, "A"),
 ("mod", "MOD", 2, 2, "A"), ("lfo", "LFO", 2, 3, "A"),
 ("fx", "FX 1-4", 3, 0, "FX"), ("fx-5-6", "FX 5-6", 3, 1, "FX"),
 ("fx-master", "FX MSTR", 3, 2, "FX"), ("arp", "ARP", 3, 3, "ARP"),
 ("mixer", "MIXER", 4, 0, None), ("stack", "STACK", 4, 1, None),
 ("browse", "BROWSE", 4, 2, None),
]

def font(sz, bold=False):
    p = "/usr/share/fonts/truetype/dejavu/DejaVuSans%s.ttf" % ("-Bold" if bold else "")
    return ImageFont.truetype(p, max(8, int(sz)))

def text_c(d, cx, cy, s, sz=12, col=TXT, bold=False, anchor="mm"):
    d.text((cx, cy), str(s), font=font(sz, bold), fill=col + (255,) if len(col) == 3 else col, anchor=anchor)

def fit(s, w, sz):
    s = str(s)
    while sz > 8 and font(sz).getlength(s) > w:
        sz -= 1
    if font(sz).getlength(s) > w:
        while s and font(sz).getlength(s + "…") > w:
            s = s[:-1]
        s += "…"
    return s, sz

def border_color(img, x, y, w, h):
    px = []
    for xx in range(max(0, x - 2), min(1280, x + w + 2)):
        for yy in (y - 2, y + h + 1):
            if 0 <= yy < 628: px.append(img.getpixel((xx, yy))[:3])
    for yy in range(max(0, y), min(628, y + h)):
        for xx in (x - 2, x + w + 1):
            if 0 <= xx < 1280: px.append(img.getpixel((xx, yy))[:3])
    if not px: return (20, 20, 25)
    # mode of quantized border (flat mockup panels)
    from collections import Counter
    q = Counter(tuple(v // 8 * 8 for v in p) for p in px).most_common(1)[0][0]
    near = [p for p in px if all(abs(p[i] - q[i]) < 16 for i in range(3))] or px
    return tuple(int(statistics.median(p[i] for p in near)) for i in range(3))

def lum(c): return .3 * c[0] + .59 * c[1] + .11 * c[2]

# ---------------- TUI shapes (SDK ui-reference / proven family route) -------
def _act(on, handler):
    return {"version": 1, "onAction": on, "handler": handler,
            "handleName": "Data", "additionalData": ""}
def action_q():
    return [_act("Mouse Down", "Q-Link")]
def action_toggle():
    # Proven family form (shadow_skin.py shTrig/shRow; Hydrasonic G1 rows):
    # a Value label over a Button takes the touch, so rows/triggers MUST
    # toggle on Mouse Down themselves -- actions=[] was the dead-tap bug.
    return [_act("Mouse Down", "Toggle Switch"), _act("Enter Pressed", "Toggle Switch")]
def action_q_toggle():
    return [_act("Mouse Down", "Q-Link"), _act("Enter Pressed", "Toggle Switch")]

def defn(children, actions=None, bg="0"):
    side = lambda: {"version": 1, "colour": bg, "image": ""}
    return {"version": 4, "actions": action_q() if actions is None else actions,
            "backgroundData": {"version": 1, "focussed": side(), "unfocussed": side()},
            "ignoreMousePresses": False, "disableCoarseDataWheel": False,
            "repeats": 1, "hideQLinkBounds": True, "componentsData": children}

def entry(name, typ, data, b, focus="No", remap=None, vis="Always", invalid="Show"):
    return {"version": 2,
            "componentData": {"version": 1, "name": name, "type": typ, "data": data},
            "handle remapping": {"version": 1, "map": [{"key": k, "value": v} for k, v in (remap or [])]},
            "bounds": {"version": 1, "acceptsHWFocus": focus, "showWhenDataModelInvalid": invalid,
                       "whenVisible": vis, "boundsType": "Absolute",
                       "bounds": "%d %d %d %d" % tuple(int(v) for v in b)}}

def focus_child(w, h):
    return entry("focus", "Focus", {"version": 1, "backgroundColour": "00000000",
                 "outlineColour": "00000000", "backgroundInset": 0.0, "outlineThickness": 0.0},
                 (0, 0, w, h), vis="WhenFocussed")

def tstyle(col, h, just="horizontallyCentred verticallyCentred"):
    return {"version": 1, "font": {"version": 1, "name": "Titillium Web", "style": "Regular",
            "height": float(h)}, "colour": col, "justification": just, "case": "Original"}

def argb(c): return "ff%02x%02x%02x" % c[:3]

def valueslider(col, h=16, just="horizontallyCentred verticallyCentred", drag="Vertical"):
    return {"version": 4, "knobType": "ValueSlider", "textStyle": tstyle(argb(col), h, just),
            "dragOrientation": drag, "handleName": "Data"}

def filmstrip(img, drag="Vertical"):
    return {"version": 3, "knobType": "FilmStrip", "filmStrip": img, "numFrames": FRAMES,
            "invert": False, "dragOrientation": drag, "handleName": "Data"}

def button(on, off, bid, n):
    return {"version": 2, "onImage": on, "offImage": off, "buttonId": bid,
            "numButtonsInGroup": n, "handleName": "Data", "gestureBehaviour": "Instant"}

def image_child(img, b):
    return entry("art", "Image", {"version": 2, "imageType": "Regular", "colour": "0", "image": img}, b)

def value_label(col, h, just="right verticallyCentred"):
    return {"version": 1, "textStyle": tstyle(argb(col), h, just), "type": "Value", "handleName": "Data"}

# ---------------- art --------------------------------------------------------
ART = {}
def save_art(name, img):
    if name not in ART:
        img.save(os.path.join(SKIN, name)); ART[name] = img
    return name

def knob_frame(w, h, v, style):
    S = 4; im = Image.new("RGBA", (w * S, h * S), (0, 0, 0, 1)); d = ImageDraw.Draw(im)  # alpha1: transparent centres eat taps
    cx, cy, r = w * S / 2, h * S / 2, min(w, h) * S / 2 - S
    a = math.radians(-135 + 270 * v)
    if style == "dome":
        for i in range(18, 0, -1):
            rr = r * i / 18; g = int(28 + (18 - i) * 3.2)
            d.ellipse([cx - rr, cy - rr - (18 - i) * S * .12, cx + rr, cy + rr - (18 - i) * S * .12],
                      fill=(g, g + 1, g + 7, 255))
        d.ellipse([cx - r, cy - r, cx + r, cy + r], outline=(10, 10, 14, 255), width=S)
        d.ellipse([cx - r * .35, cy - r * .62, cx + r * .25, cy - r * .18], fill=(190, 198, 215, 70))
        col = (235, 240, 250, 255); r0 = r * .45
    elif style == "ring":
        d.arc([cx - r, cy - r, cx + r, cy + r], 135, 405, fill=(52, 150, 195, 255), width=int(1.4 * S))
        rr = r * .76
        d.ellipse([cx - rr, cy - rr, cx + rr, cy + rr], outline=(80, 190, 230, 255), width=int(1.5 * S))
        r = rr; col = (140, 220, 250, 255); r0 = 0
    else:  # outline
        d.ellipse([cx - r, cy - r, cx + r, cy + r], outline=(180, 185, 200, 255), width=int(1.3 * S))
        col = (140, 220, 250, 255); r0 = 0
    d.line([cx + r0 * math.sin(a), cy - r0 * math.cos(a), cx + r * .92 * math.sin(a), cy - r * .92 * math.cos(a)],
           fill=col, width=int(1.8 * S))
    return im.resize((w, h), Image.LANCZOS)

def slider_frame(w, h, v, dark_panel, tri=False, vertical=False):
    S = 3; im = Image.new("RGBA", (w * S, h * S), (0, 0, 0, 1)); d = ImageDraw.Draw(im)
    track = (52, 130, 170, 255) if dark_panel else (36, 37, 44, 255)
    if vertical:
        cx = w * S / 2; d.line([cx, 2 * S, cx, (h - 2) * S], fill=track, width=2 * S)
        y = (2 + (h - 4) * (1 - v)) * S
        d.rounded_rectangle([cx - 10 * S, y - 5 * S, cx + 10 * S, y + 5 * S], radius=2 * S,
                            fill=(38, 39, 48, 255), outline=(12, 12, 17, 255), width=S)
        d.line([cx - 8 * S, y, cx + 8 * S, y], fill=CYAN + (255,), width=int(1.6 * S))
    else:
        cy = h * S / 2; d.line([2 * S, cy, (w - 2) * S, cy], fill=track, width=int(1.6 * S))
        x = (4 + (w - 8) * v) * S
        if tri:
            d.polygon([(x - 7 * S, cy + 8 * S), (x + 7 * S, cy + 8 * S), (x, cy - 3 * S)],
                      outline=CYAN + (255,), width=int(1.4 * S))
        else:
            d.rounded_rectangle([x - 5 * S, cy - 8 * S, x + 5 * S, cy + 8 * S], radius=2 * S,
                                fill=(38, 39, 48, 255), outline=(12, 12, 17, 255), width=S)
            d.line([x, cy - 6 * S, x, cy + 6 * S], fill=CYAN + (255,), width=int(1.6 * S))
    return im.resize((w, h), Image.LANCZOS)

def strip(name, w, h, fn):
    if name in ART: return name
    im = Image.new("RGBA", (w, h * FRAMES), (0, 0, 0, 0))
    for i in range(FRAMES):
        im.paste(fn(i / (FRAMES - 1)), (0, i * h))
    return save_art(name, im)

def btn_art(name, w, h, label, on, base=(52, 54, 64), sz=12, red=False):
    if name in ART: return name
    S = 3; im = Image.new("RGBA", (w * S, h * S), (0, 0, 0, 0)); d = ImageDraw.Draw(im)
    fill = ACCENT if on else ((110, 45, 55) if red else base)
    d.rounded_rectangle([S, S, (w - 1) * S, (h - 1) * S], radius=3 * S, fill=fill + (255,),
                        outline=(14, 15, 20, 255), width=S)
    if label == "⏻":
        col = (DARKTXT if on else DIM) + (255,); cx, cy, r = w*S/2, h*S/2, min(w,h)*S*.30
        d.arc([cx-r, cy-r+2*S, cx+r, cy+r+2*S], start=-55, end=235, fill=col, width=int(1.6*S))
        d.line([cx, cy-r-2*S, cx, cy+1*S], fill=col, width=int(1.6*S))
    elif label:
        s, z = fit(label, (w - 6) * S, sz * S)
        d.text((w * S / 2, h * S / 2), s, font=font(z, bold=True),
               fill=(DARKTXT if on or lum(fill) > 105 else TXT) + (255,), anchor="mm")
    return save_art(name, im.resize((w, h), Image.LANCZOS))

def overlay_art(name, w, h, on):
    if name in ART: return name
    # alpha 1, never 0: hosts skip fully transparent button art (hit test)
    im = Image.new("RGBA", (max(1, w), max(1, h)), (0, 0, 0, 1))
    if on:
        d = ImageDraw.Draw(im)
        d.rectangle([0, 0, w - 1, h - 1], fill=(96, 196, 238, 55), outline=CYAN + (255,), width=2)
    return save_art(name, im)

# ---------------- control classification ------------------------------------
def knob_style(page, c):
    if page in ("osc-zoom", "filter-zoom", "mod", "lfo"): return "outline"
    if page in ("arp", "browse"): return "ring"
    if page == "main-global" and c["bounds"][0] < 1050: return "ring"
    return "dome"

LABELS = {"arp_step_tie": "TIE", "mod_invert": "INVERT", "orb_attractor": "ATTRACTOR",
          "mutate": "Mutate", "clear": "Clear", "prev_patch": "▲", "next_patch": "▼"}
def btn_label(page, c, key):
    x, y, w, h = c["bounds"]
    if key == "arp_on": return "⏻" if w <= 24 else "ARP"
    if key.endswith("_mute"): return "M"
    if key.endswith("_solo"): return "SOLO" if w > 40 else "S"
    if key.endswith("_power"): return "⏻"
    if page == "orb" and key == "mutate": return "DICE" if x > 800 else "MUTATE"
    if page == "orb" and key == "clear": return "CLEAR"
    if key == "clear" and w >= 100: return "CLEAR"
    return LABELS.get(key, key.replace("_", " ").upper())

PREFIX = {"live_slot": "Live Slot", "stack_patch_step": "STEP", "orb_x": "X", "orb_y": "Y", "orb_inertia": "INERTIA"}

DEFS = {}; DEVIATIONS = []; MANIFEST = {"pages": {}}
_counter = [0]
def uniq(p):
    _counter[0] += 1; return f"{p}{_counter[0]}"

def field_art(page, c, key, mock, p):
    """Widget background from the mockup seat crop, value area cleared.
    Returns (image, value_bounds, text_colour, font_h)."""
    x, y, w, h = c["bounds"]
    crop = mock.crop((x, y, x + w, y + h)).convert("RGBA"); d = ImageDraw.Draw(crop)
    name = uniq("field") + ".png"
    # FX type: silver module + cyan oval kept, oval repainted
    if (key.startswith(("fx_", "mst_")) and key.endswith("_type") and h >= 40):
        d.rounded_rectangle([10, 15, w - 10, 37], radius=11, fill=(112, 202, 232, 255),
                            outline=(40, 90, 120, 255), width=1)
        d.rounded_rectangle([14, 17, w - 14, 25], radius=4, fill=(170, 230, 250, 160))
        # no dead dropdown triangle: the oval IS the control (drag/wheel/Q-Link)
        d.rectangle([w // 2 - 16, 0, w // 2 + 16, 13], fill=crop.getpixel((8, 6))[:3] + (255,))
        save_art(name, crop); return name, (6, 8, w - 12, 36), DARKTXT, 14
    # large waveform / card seats: art kept, live value in a cleared strip
    if h >= 44 and key.endswith(("_wavetable",)) and page == "browse":
        d.rectangle([34, 0, w, 32], fill=(18, 19, 24, 255))
        save_art(name, crop); return name, (34, 2, w - 36, 26), CYAN, 14
    if h >= 44:
        strip_h = 22 if h >= 60 else 17
        d.rectangle([2, h - strip_h, w - 2, h - 1], fill=(16, 18, 28, 255))
        save_art(name, crop); return name, (4, h - strip_h, w - 8, strip_h - 1), CYAN, 14
    # normal field: box/border kept, interior AND dead arrow strip cleared;
    # the ValueSlider covers the whole value area (tap focuses, drag/wheel steps)
    from collections import Counter
    cols = Counter(crop.getpixel((xx, yy))[:3] for xx in range(3, max(4, w - 3), 2)
                   for yy in range(3, max(4, h - 3), 2))
    dom = cols.most_common(1)[0][0]
    left = 3
    if x < 30 and key in ("browser_directory", "now_category"): left = 92
    if key == "now_type" and x == 104: left = 44
    if page == "browse" and key in ("browser_directory", "now_type") and y < 90: left = 92 if key == "browser_directory" else 52
    d.rectangle([left, 3, w - 4, h - 4], fill=dom + (255,))
    col = DARKTXT if lum(dom) > 100 else CYAN
    pref = None
    if c["type"] in ("field", "stepper") and key in PREFIX and w > 100: pref = PREFIX[key]
    if key == "stack_slot_select" and page == "stack": pref = "SLOT"
    if pref:
        text_c(d, w / 2 - 22, h / 2, pref, 12, col, bold=True)
        save_art(name, crop); return name, (int(w / 2 + 4), 1, 34, h - 2), col, 15
    save_art(name, crop)
    just_w = w - 4 - left
    return name, (left, 1, max(20, just_w), h - 2), col, 16 if h >= 26 else 14

def make_control(page, c, mock, ctx):
    """Returns dict(spec) or None for print/blank seats. ctx: counters."""
    key = ALIAS.get(c["key"], c["key"]); typ = c["type"]
    x, y, w, h = c["bounds"]
    if c["key"] == "view" or typ in ("zoom", "flat", "range-marker") or c["key"] in (
            "voices_flat", "signal_path_flat", "orb_cursor", "quad_fader_display"):
        return None
    if typ == "display" and c["key"] == "directory":
        return None  # library art print, kept
    # browser footer number seat: 413 display is the name, never a number;
    # the real page number is browser_directory 450
    if key == "now_patch" and typ == "field":
        key = "browser_directory"
    if page == "main-global" and key == "send_delay_level" and typ == "hslider":
        # Wallace Dec 11: top DELAY slider out (DELAY knob right + FX pages
        # keep it), TRANSPOSE there instead; PART LEVEL is already level.
        _tk = next((k for k in BYKEY if k in ("transpose", "master_transpose", "patch_transpose")), None)
        if not _tk:
            return "skip"
        key = _tk  # int in a slider seat -> stepped-field box below
    p = BYKEY[key]; idx = p["index"]
    spec = {"key": key, "idx": idx, "bounds": c["bounds"], "mock_type": typ,
            "kind": None, "def": None, "focus": "Yes", "render": None}
    # ---- browser rows: tap button + live value label
    if 455 <= idx <= 466:
        on = overlay_art(f"row_on_{w}x{h}.png", w, h, True)
        # selection bar art (not just outline)
        if on not in getattr(make_control, "_row", set()):
            im = Image.new("RGBA", (w, h), (49, 62, 135, 255)); im.save(os.path.join(SKIN, on)); ART[on] = im
            make_control._row = getattr(make_control, "_row", set()) | {on}
        off = overlay_art(f"row_off_{w}x{h}.png", w, h, False)
        nm = f"omRow{w}x{h}"
        if nm not in DEFS:
            DEFS[nm] = defn([focus_child(w, h),
                             entry("row", "Button", button(on, off, 1, 1), (0, 0, w, h)),
                             entry("value", "Label", value_label(TXT, 16, "left verticallyCentred"), (8, 0, w - 12, h))],
                            actions=action_toggle())
        spec.update(kind="row", **{"def": nm}); return spec
    if typ == "display" and key == "arp_mode":
        typ = "selector"  # real param in a box: a working field, not a readout
    # ---- read-only live displays pictured as boxes
    if typ == "display":
        nm = uniq("omDisp")
        art, vb, col, fh = (None, (4, 0, w - 8, h), CYAN, 16)
        if page == "browse" and key == "now_patch":
            # library art kept in background; name strip cleared there
            DEFS[nm] = defn([entry("value", "Label", value_label(TXT, 20, "horizontallyCentred verticallyCentred"),
                                   (0, h - 78, w, 34))], actions=[])
            spec.update(kind="display", focus="No", render=("label", (0, h - 78, w, 34), TXT, 17), **{"def": nm})
            return spec
        art, vb, col, fh = field_art(page, c, key, mock, p)
        DEFS[nm] = defn([image_child(art, (0, 0, w, h)),
                         entry("value", "Label", value_label(col, fh, "horizontallyCentred verticallyCentred"), vb)],
                        actions=[])
        spec.update(kind="display", focus="No", render=("field", art, vb, col, fh), **{"def": nm})
        return spec
    # ---- quad lanes: real quad_select radio buttons over lane art
    if typ == "lane":
        i = ctx["lane"]; ctx["lane"] += 1
        on = overlay_art(f"lane_on_{w}x{h}.png", w, h, True); off = overlay_art(f"lane_off_{w}x{h}.png", w, h, False)
        nm = uniq("omLane")
        DEFS[nm] = defn([entry("lane", "Button", button(on, off, i, 4), (0, 0, w, h))])
        spec.update(kind="lane", seg=i, nseg=4, **{"def": nm}); return spec
    # ---- radios / lists
    if typ in ("radio", "list"):
        return make_radio(page, c, key, p, spec, ctx)
    # ---- toggles and triggers
    if typ in ("toggle", "trigger"):
        lab = btn_label(page, c, key)
        base = (116, 116, 128) if (page in ("main-global", "main-layers", "mixer") and x >= 300 and y > 200) else (52, 54, 64)
        if key == "master_filter_mode":
            on = btn_art(uniq("btn") + ".png", w, h, "HPF", True, base, 12)
            off = btn_art(uniq("btn") + ".png", w, h, "LPF", True, base, 12)
        else:
            red = page == "orb" and key == "mutate" and 300 < x < 800
            on = btn_art(uniq("btn") + ".png", w, h, lab, True, base, 13 if h >= 26 else 11, red)
            off = btn_art(uniq("btn") + ".png", w, h, lab, False, base, 13 if h >= 26 else 11, red)
        nm = uniq("omBtn")
        DEFS[nm] = defn([focus_child(w, h), entry("btn", "Button", button(on, off, 1, 1), (0, 0, w, h))],
                        actions=action_q_toggle() if typ == "toggle" else action_toggle())
        spec.update(kind=typ, render=("button", on, off), **{"def": nm}); return spec
    # ---- knobs
    if typ == "knob" and p["type"] == "float":
        st = knob_style(page, c)
        img = strip(f"knob_{st}_{w}x{h}.png", w, h, lambda v: knob_frame(w, h, v, st))
        nm = f"omKnob_{st}_{w}x{h}"
        if nm not in DEFS:
            DEFS[nm] = defn([focus_child(w, h), entry("knob", "Knob", filmstrip(img, "Vertical"), (0, 0, w, h))])
        spec.update(kind="knob", render=("strip", img), **{"def": nm}); return spec
    # ---- sliders (continuous; stepped sliders become stepped text fields)
    if typ in ("hslider", "vslider") and p["type"] == "float":
        bgc = border_color(mock, x, y, w, h); dark = lum(bgc) < 70
        tri = page == "main-global" and 500 < x < 1060 and y > 300
        vert = typ == "vslider"
        img = strip(f"{'v' if vert else 'h'}slider_{w}x{h}_{'d' if dark else 'l'}{'t' if tri else ''}.png",
                    w, h, lambda v: slider_frame(w, h, v, dark, tri, vert))
        nm = uniq("omSlider") if (not vert and w >= 150) else f"omSlider_{img[:-4]}"
        if nm not in DEFS:
            ch = [focus_child(w, h),
                  entry("slider", "Knob", filmstrip(img, "Vertical" if vert else "Horizontal"), (0, 0, w, h))]
            DEFS[nm] = defn(ch)  # no Value label over the strip: it eats the touch
        spec.update(kind=typ, render=("strip", img), **{"def": nm}); return spec
    # ---- everything else pictured: stepped / float text field in its seat
    # selectors, steppers, fields, patch field, stepped knobs & sliders.
    # Long lists are vertical-drag stepped text fields with exact
    # replacementStrings (stated exception); 413 has NO replacementStrings.
    if typ == "knob":   # stepped knob seat: value field, not a drag knob
        nm = uniq("omStep")
        art = btn_art(uniq("step") + ".png", w, h, "", False, (24, 30, 46))
        DEFS[nm] = defn([focus_child(w, h), image_child(art, (0, 0, w, h)),
                         entry("field", "Knob", valueslider(CYAN, 15), (0, 0, w, h))])
        spec.update(kind="stepped-field", render=("field", art, (0, 0, w, h), CYAN, 13), **{"def": nm})
        return spec
    if typ in ("hslider", "vslider"):  # stepped slider seat
        nm = uniq("omStep")
        art = btn_art(uniq("step") + ".png", w, h, "", False, (24, 30, 46))
        DEFS[nm] = defn([focus_child(w, h), image_child(art, (0, 0, w, h)),
                         entry("field", "Knob", valueslider(CYAN, 15), (0, 0, w, h))])
        spec.update(kind="stepped-field", render=("field", art, (0, 0, w, h), CYAN, 13), **{"def": nm})
        return spec
    art, vb, col, fh = field_art(page, c, key, mock, p)
    nm = "omPatch" if key == "now_patch" and w > 200 and page != "browse" else uniq("omField")
    if nm not in DEFS or nm != "omPatch":
        DEFS[nm] = defn([focus_child(w, h), image_child(art, (0, 0, w, h)),
                         entry("field", "Knob", valueslider(col, 19 if key == "now_patch" else fh), vb)])
    spec.update(kind="patch" if key == "now_patch" else "field",
                render=("field", art, vb, col, 17 if key == "now_patch" else fh - 2), **{"def": nm})
    spec["value_label"] = True
    return spec

def seg_defs(segs, n, prefix):
    """One Button-only component PER SEGMENT (shadow_skin shSeg / Mirage
    v1.7.4 mxKey / Hydrasonic hyBtn: the device-proven radio form).
    v1.0.0 packed every segment as Button children of ONE focusable
    custom component -- no proven family skin does that, and category
    taps did nothing on hardware."""
    out = []
    for i, (sx, sy, sw, sh, on, off) in enumerate(segs):
        nm = uniq(prefix)
        DEFS[nm] = defn([entry("seg", "Button", button(on, off, i, n), (0, 0, sw, sh))])
        out.append(nm)
    return out

def make_radio(page, c, key, p, spec, ctx):
    x, y, w, h = c["bounds"]; typ = c["type"]
    # mixer stack rows: one radio button per row seat
    if page == "mixer" and key == "stack_slot_select":
        i = ctx["stackrow"]; ctx["stackrow"] += 1
        lab = f"Stack Slot {i+1}"
        on = btn_art(uniq("btn") + ".png", w, h, lab, True, (22, 23, 27), 13)
        off = btn_art(uniq("btn") + ".png", w, h, lab, False, (22, 23, 27), 13)
        nm = uniq("omRadio1")
        DEFS[nm] = defn([entry("seg", "Button", button(on, off, i, 4), (0, 0, w, h))])
        spec.update(kind="radio", seg=i, nseg=4, render=("radio1", on, off), **{"def": nm}); return spec
    # arp grid: 32 tap columns over the printed grid + step buttons
    if key == "arp_step_select":
        H = 148  # grid 366..462 + step buttons below, one tap column each
        spec["bounds"] = [x, y, w, H]
        segs = []
        for i in range(32):
            sx = round(i * w / 32); sw = round((i + 1) * w / 32) - sx
            on = overlay_art(f"arp_on_{sw}x{H}.png", sw, H, True)
            off = overlay_art(f"arp_off_{sw}x{H}.png", sw, H, False)
            segs.append((sx, 0, sw, H, on, off))
        sd = seg_defs(segs, 32, "omArpStep")
        spec.update(kind="radio", nseg=32, segs=segs, seg_defs=sd, overlay=True, **{"def": sd[0]}); return spec
    if typ == "list":
        labels = p["options"]; n = len(labels); sh = min(36, h // n) if n >= 13 else 30
        segs = []
        for i, lab in enumerate(labels):
            on = btn_art(uniq("list") + ".png", w, sh - 2, "", True, (49, 62, 135))
            # repaint: left-aligned label, selection blue when on
            for nm2, fill, col in ((on, (49, 62, 135), TXT),):
                im = Image.new("RGBA", (w, sh - 2), fill + (255,)); d = ImageDraw.Draw(im)
                d.text((10, (sh - 2) / 2), lab, font=font(13, True), fill=col + (255,), anchor="lm")
                im.save(os.path.join(SKIN, nm2)); ART[nm2] = im
            off = uniq("list") + ".png"
            im = Image.new("RGBA", (w, sh - 2), (20, 20, 20, 255)); d = ImageDraw.Draw(im)
            d.text((10, (sh - 2) / 2), lab, font=font(13), fill=TXT + (255,), anchor="lm")
            save_art(off, im)
            segs.append((0, i * sh, w, sh - 2, on, off))
        sd = seg_defs(segs, n, "omListSeg")
        spec.update(kind="radio", nseg=n, segs=segs, seg_defs=sd, **{"def": sd[0]}); return spec
    # segmented radios
    if key == "mod_select": labels, cols = [str(i + 1) for i in range(48)], 16
    elif key in ("live_slot", "lfo_select"):
        labels = [(f"Slot {i+1}" if w > 500 and key == "live_slot" else str(i + 1)) for i in range(8)]; cols = 8
    elif key == "vcurve_preset": labels, cols = ["1", "2", "3", "4", "5"], 5
    elif p["type"] == "options": labels, cols = p["options"], len(p["options"])
    else:
        labels = [str(v) for v in range(p["min"], p["max"] + 1)]; cols = len(labels)
    n = len(labels); rows = math.ceil(n / cols)
    segs = []
    for i, lab in enumerate(labels):
        r, cc = divmod(i, cols)
        sx = round(cc * w / cols); sw = round((cc + 1) * w / cols) - sx - 3
        sy = round(r * h / rows); sh = round((r + 1) * h / rows) - sy - 3
        base = (52, 54, 64)
        on = btn_art(uniq("seg") + ".png", sw, sh, lab, True, base, 12)
        off = btn_art(uniq("seg") + ".png", sw, sh, lab, False, base, 12)
        segs.append((sx, sy, sw, sh, on, off))
    sd = seg_defs(segs, n, "omSeg")
    spec.update(kind="radio", nseg=n, segs=segs, seg_defs=sd, **{"def": sd[0]}); return spec

# ---------------- background print seats -------------------------------------
def print_strip(d, b, labels, active, col=DIM, sz=12):
    x, y, w, h = b
    for i, lab in enumerate(labels):
        cx = x + w * (i + .5) / len(labels)
        on = lab == active
        text_c(d, cx, y + h / 2, lab, sz, CYAN if on else col, bold=True)
        if on:
            d.line([cx - w / len(labels) / 2 + 8, y + h - 3, cx + w / len(labels) / 2 - 8, y + h - 3],
                   fill=CYAN + (255,), width=2)

def paint_print(page, c, bg, mock, active):
    x, y, w, h = c["bounds"]; d = ImageDraw.Draw(bg)
    key, typ = c["key"], c["type"]
    if typ == "display" and key == "directory":
        return  # library art kept as print
    if key == "orb_cursor":
        # rings kept as print; centre cursor dot removed (no display param)
        d.ellipse([x + w/2 - 17, y + h/2 - 17, x + w/2 + 17, y + h/2 + 17], fill=(13, 17, 30, 255))
        d.line([x + w/2, y + h/2 - 17, x + w/2, y + h/2 + 17], fill=(52, 90, 130, 255), width=1)
        d.line([x + w/2 - 17, y + h/2, x + w/2 + 17, y + h/2], fill=(52, 90, 130, 255), width=1)
        return
    if typ == "range-marker":
        d.rectangle([x, y, x + w + 74, y + h], fill=(14, 18, 34, 255))
        for gx in range(x, x + w + 74, 8): d.line([gx, y, gx, y + h], fill=(30, 42, 74, 255))
        return
    bgc = (55, 63, 124) if w in (645, 368) else border_color(mock, x, y, w, h)
    d.rectangle([x - 1, y - 1, x + w, y + h], fill=bgc + (255,))
    if key == "quad_fader_display":
        d.line([x, y + h/2, x + w, y + h/2], fill=(40, 110, 130, 255), width=2); return
    if key == "voices_flat": text_c(d, x + w/2, y + h/2, "32", 13, DIM, True); return
    if key == "signal_path_flat": text_c(d, x + w/2, y + h/2, "Layers > FX", 12, DIM); return
    if typ == "flat":
        text_c(d, x + w/2, y + h/2, "ORB" if page == "orb" else "STACK MODE", 14, TXT, True); return
    if typ == "zoom":
        if page == "quadzone": text_c(d, x + w/2, y + h/2, "QUADZONE", 15, TXT, True)
        return
    # view seats -> print
    if w == 645:
        print_strip(d, c["bounds"], ["ORB", "MAIN", "A", "B", "C", "D", "FX", "ARP"], active, (200, 205, 230), 13)
    elif w == 368:
        print_strip(d, c["bounds"], ["MIXER", "FX", "LIVE", "STACK"],
                    "MIXER" if page == "mixer" else "STACK", (200, 205, 230), 12)
    elif w == 154:
        text_c(d, x + w/2, y + h/2, "MULTI" if page in ("mixer", "stack") else "PATCH", 11, CYAN, True)
    elif w == 164 and page in ("main-global", "main-layers"):
        print_strip(d, c["bounds"], ["GLOBAL", "LAYERS"], "GLOBAL" if page == "main-global" else "LAYERS", DIM, 11)
    elif w == 164:
        print_strip(d, c["bounds"], ["MOD", "LFO"], "MOD" if page == "mod" else "LFO", DIM, 11)
    elif w == 352:
        print_strip(d, c["bounds"], ["FX 1-4", "FX 5-6", "MASTER"],
                    {"fx": "FX 1-4", "fx-5-6": "FX 5-6", "fx-master": "MASTER"}[page], DIM, 11)
    elif w == 680:
        print_strip(d, c["bounds"], ["WAVE", "UNISON", "HARM", "FM", "RING", "SHIFT", "WS", "GRANULAR"], "WAVE", DIM, 10)
    elif w == 274:
        print_strip(d, c["bounds"], ["FADER", "NOTES", "VELO"], "FADER", DIM, 11)
    elif w == 161:
        print_strip(d, c["bounds"], ["NOTES", "VELO"], "NOTES", DIM, 11)
    elif w == 213:
        print_strip(d, c["bounds"], ["AMP", "FILTER", "MODS"], "AMP", TXT, 11)
    elif w == 276 and h == 160:
        labs = ["WAVE", "UNISON", "FM", "RING MOD", "FREQ SHIFT", "WAVESHAPER", "HARMONIA", "GRANULAR"]
        for i, lab in enumerate(labs):
            r, cc = divmod(i, 2)
            text_c(d, x + w * (cc + .5) / 2, y + h * (r + .5) / 4, lab, 11, CYAN if i == 0 else DIM, True)
        d.line([x + 10, y + h/4 - 4, x + w/2 - 10, y + h/4 - 4], fill=CYAN + (255,), width=2)
    elif w == 852:
        for i, lab in enumerate("ABCD"):
            text_c(d, x + 75 + i * 238, y + h/2, lab, 12, CYAN, True)
    elif x == 12 and y == 108:
        text_c(d, x + w/2, y + h/2, "Browse", 11, CYAN, True)
    elif page == "browse" and w == 110:
        text_c(d, x + w/2, y + h/2, "Browse", 12, CYAN, True)
    elif w == 156 and y == 240:
        text_c(d, x + w/2, y + h/2, "QUADZONE", 11, DIM, True)
    elif w == 58:
        text_c(d, x + w/2, y + h/2 - 7, "QUAD", 10, CYAN, True)
        text_c(d, x + w/2, y + h/2 + 8, "ZONE", 10, CYAN, True)
    # menu / zoom / close icons: blanked

CLEAR = {  # stale printed values outside control seats (program 0 truth)
 "main-layers": [(790, 284, 210, 34), (790, 350, 210, 34), (790, 416, 210, 34), (790, 482, 210, 34)],
 "lfo": [(600, 456, 120, 24), (1030, 414, 180, 34), (420, 584, 760, 18)],
 "browse": [(820, 300, 434, 14), (1070, 594, 205, 34)] + [(706, 163 + i * 74, 38, 22) for i in range(6)],
 "arp": [(512, 588, 46, 16)],
 "main-global": [(772, 495, 36, 15)],
 "quadzone": [], "osc-zoom": [(858, 236, 34, 26)], "filter-zoom": [(858, 236, 34, 26)],
}

def main():
    shutil.rmtree(SKIN, ignore_errors=True); os.makedirs(os.path.join(SKIN, "browser_images"))
    os.makedirs(COMP, exist_ok=True)
    tabs = []; qmap_entries = []; used_params = set()
    for page, tabname, fn, sub, active in PAGES:
        mock = Image.open(os.path.join(MOCK, "composites", f"ominous-{page}.png")).convert("RGBA")
        bg = mock.copy(); ctx = {"lane": 0, "stackrow": 0}
        specs = []
        for c in CONTROLS[f"ominous-{page}.png"]:
            s = make_control(page, c, mock, ctx)
            if s == "skip":
                continue
            if s is None:
                paint_print(page, c, bg, mock, active)
            else:
                specs.append(s)
                if not (s["kind"] in ("lane",) or s.get("overlay") or
                        (s["kind"] == "display" and page == "browse")):
                    x, y, w, h = s["bounds"]
                    ImageDraw.Draw(bg).rectangle([x - 1, y - 1, x + w, y + h],
                                                 fill=border_color(mock, x, y, w, h) + (255,))
                if s["kind"] == "lane":  # stale WT text out, layer letter print
                    x, y, w, h = s["bounds"]; d = ImageDraw.Draw(bg)
                    d.rectangle([x + 300, y + 4, x + 560, y + h - 5], fill=mock.getpixel((x + 80, y + h // 2))[:3] + (255,))
                    text_c(d, x + w/2, y + h/2, "ABCD"[s["seg"]], 13, TXT, True)
                if s["kind"] == "display" and page == "browse":
                    x, y, w, h = s["bounds"]
                    ImageDraw.Draw(bg).rectangle([x, y + h - 92, x + w, y + h], fill=(16, 16, 18, 255))
        # dead pictured glyphs out (no decoration): fake scrollbars, FX rack
        # up/down arrows.  Directory paging is the real DIRECTORY field +
        # prev/next triggers; FX type is the oval field itself.
        _dead = []
        if any(s2["kind"] == "row" and s2["bounds"][0] == 12 for s2 in specs):
            _dead.append((268, 252, 22, 300))       # browser-column scrollbar
        if page == "browse":
            _dead += [(609, 118, 12, 462, (20,20,20)), (784, 118, 12, 462, (20,20,20)), (1239, 308, 12, 276, (20,20,20))]
        if page == "main-global":
            ImageDraw.Draw(bg).rectangle([930, 565, 1020, 579], fill=(16, 17, 22, 255))
            text_c(ImageDraw.Draw(bg), 974, 572, "TRANSPOSE", 10, DIM, True)
        if page in ("fx", "fx-5-6", "fx-master"):
            _dead.append((1246, 258, 30, 356))      # rack up/down arrows
        for _r in _dead:
            x, y, w, h = _r[:4]
            ImageDraw.Draw(bg).rectangle([x, y, x + w, y + h],
                                         fill=(_r[4] if len(_r) > 4 else border_color(mock, x, y, w, h)) + (255,))
        for (x, y, w, h) in CLEAR.get(page, []):
            ImageDraw.Draw(bg).rectangle([x, y, x + w, y + h],
                                         fill=border_color(mock, x, y, w, h) + (255,))
        # mixer / stack: no patch well in mockup; 413 seated in empty indigo
        if page in ("mixer", "stack"):
            c = {"key": "now_patch", "type": "patch-field", "bounds": [330, 112, 262, 32], "note": ""}
            # draw well into mock copy so field_art crops a real box
            d = ImageDraw.Draw(mock); d.rounded_rectangle([330, 112, 592, 144], radius=5,
                                                          fill=(22, 23, 27, 255), outline=(14, 15, 19, 255))
            d.polygon([(576, 122), (584, 122), (580, 117)], fill=DIM + (255,))
            d.polygon([(576, 134), (584, 134), (580, 139)], fill=DIM + (255,))
            s = make_control(page, c, mock, ctx); specs.append(s)
            ImageDraw.Draw(bg).rectangle([329, 111, 592, 144], fill=(55, 63, 124, 255))
        bg.convert("RGB").save(os.path.join(SKIN, f"bg_{page}.png"))
        # 413 first focusable on every page (big knob)
        patch = [s for s in specs if s["idx"] == 413 and s["kind"] == "patch"]
        assert len(patch) == 1, (page, patch)
        specs = patch + [s for s in specs if s is not patch[0]]
        children = []
        for s in specs:
            used_params.add(s["idx"])
            if s.get("seg_defs"):  # proven radio: one instance per segment
                for i, ((sx, sy, sw, sh, _on, _off), dn) in enumerate(zip(s["segs"], s["seg_defs"])):
                    children.append(entry(f"{BYKEY[s['key']]['name']} {i}", dn,
                                          {"version": 1, "handleName": "Data"},
                                          (s["bounds"][0] + sx, s["bounds"][1] + sy, sw, sh),
                                          focus="Yes" if i == 0 else "No",
                                          remap=[("Data", f"Parameter {s['idx']}")], invalid="Hide"))
                continue
            children.append(entry(BYKEY[s["key"]]["name"], s["def"],
                                  {"version": 1, "handleName": "Data"}, s["bounds"],
                                  focus=s["focus"], remap=[("Data", f"Parameter {s['idx']}")],
                                  invalid="Hide"))
        root = f"omPage_{page}"
        DEFS[root] = defn([image_child(f"bg_{page}.png", (0, 0, 1280, 628))] + children, actions=[])
        tabs.append({"version": 3, "tabName": tabname, "fnKeyIndex": fn, "fnKeySubIndex": sub,
                     "qlinkBoundsData": ["0 0 0 0"], "componentName": root,
                     "initialSize": "0 0 1280 628", "scale": 1.0})
        # ---- Q-Links: primary <=16, visual reading order, 0 on rows/triggers/readouts
        def reading(s): return (s["bounds"][1] // 18, s["bounds"][0])
        cand = {}
        for s in specs:
            if s["kind"] in ("row", "trigger", "display"): continue
            x, y, w, h = s["bounds"]
            s = dict(s); s["_body"] = page == "browse" or (x >= 300 and y >= 165)
            if s["idx"] not in cand or (s["_body"] and not cand[s["idx"]]["_body"]):
                cand[s["idx"]] = s
        if page in ("main-global", "browse"):
            cand[413] = dict(patch[0], _body=True)
        def prio(s):
            if s["idx"] == 413: return -1
            if (page == "browse" and s["idx"] in (414, 415, 450)) or "transpose" in s["key"]: return 0
            if not s.get("_body"): return 3
            return 1 if s["kind"] in ("knob", "hslider", "vslider") else 2
        chosen = sorted(cand.values(), key=lambda s: (prio(s), reading(s)))[:16]
        chosen = sorted(chosen, key=lambda s: (0, 0) if s["idx"] == 413 and page == "main-global" else reading(s))
        q = {f"Q-Link {i+1}": (chosen[i]["idx"] if i < len(chosen) else -1) for i in range(16)}
        qmap_entries.append({"Tab": fn + 1, "SubTab": sub + 1, "Bank Direction": "RowTopDown", "Q-Links": q})
        touch_unique = sorted({s["idx"] for s in specs if s["kind"] not in ("row", "trigger", "display")})
        MANIFEST["pages"][page] = {
            "tab": tabname, "fn": fn, "sub": sub, "touch_instances": len(specs),
            "touch_unique_settable": touch_unique,
            "qlinks": [s["idx"] for s in chosen],
            "qlink_uncovered_settable": [i for i in touch_unique if i not in {s["idx"] for s in chosen}],
            "specs": [{k: v for k, v in s.items() if k != "segs"} for s in specs]}
        render_composite(page, bg, specs)
    # replacementStrings: exact options / int ranges for used stepped params,
    # NEVER 413, never rows
    reps = []
    for idx in sorted(used_params):
        p = PARAMS[idx]
        if idx == 413 or 455 <= idx <= 466: continue
        if p["type"] == "options": reps.append({"key": f"Parameter {idx}", "value": list(p["options"])})
        elif p["type"] == "int": reps.append({"key": f"Parameter {idx}",
                                              "value": [str(v) for v in range(p["min"], p["max"] + 1)]})
    tui = {"pageData": {"version": 1,
           "componentDefinitions": {"version": 2, "importFiles": [],
               "localComponentDefinitions": [{"key": k, "value": v} for k, v in DEFS.items()]},
           "replacementStrings": reps,
           "info": {"version": 1, "type": "CompleteDescription"}, "tabs": tabs}}
    json.dump(tui, open(os.path.join(SKIN, "TUI.json"), "w"), indent=1)
    main_q = qmap_entries[0]["Q-Links"]
    ql = {"version": 4, "info": {"version": 1, "type": "CompleteDescription"},
          "Screen Mode Q-Links": {"version": 4, "map": qmap_entries},
          "Program Mode Q-Links": main_q}
    for f in ("Q-Links.json", "Q-Links - 8by1.json"):
        json.dump(ql, open(os.path.join(SKIN, f), "w"), indent=1)
    # thumbnail: 270x110 centre crop of populated MAIN GLOBAL
    im = Image.open(os.path.join(COMP, "ominous-main-global.png")).convert("RGB")
    s = 110 / 628 * 2.2; im2 = im.resize((int(1280 * s), int(628 * s)), Image.LANCZOS)
    cx, cy = im2.width // 2, im2.height // 2
    im2.crop((cx - 135, cy - 55, cx + 135, cy + 55)).save(
        os.path.join(SKIN, "browser_images", "soundsmode.png"))
    MANIFEST["used_params"] = sorted(used_params)
    MANIFEST["replacement_entries"] = len(reps)
    json.dump(MANIFEST, open(os.path.join(ROOT, "face", "skin-manifest.json"), "w"), indent=1, default=str)
    print("pages", len(tabs), "defs", len(DEFS), "art", len(ART), "used", len(used_params), "reps", len(reps))

def render_composite(page, bg, specs):
    im = bg.convert("RGBA").copy()
    for s in specs:
        x, y, w, h = s["bounds"]; disp, norm = SURF.get(s["idx"], ("0", 0.5))
        p = PARAMS[s["idx"]]; d = ImageDraw.Draw(im)
        k = s["kind"]
        if k == "row":
            if norm > .5: d.rectangle([x, y, x + w, y + h], fill=(49, 62, 135, 255))
            t, z = fit(disp, w - 14, 13); d.text((x + 8, y + h/2), t, font=font(z), fill=TXT + (255,), anchor="lm")
        elif k in ("knob", "hslider", "vslider"):
            strip_im = ART[s["render"][1]]; i = round(max(0, min(1, norm)) * (FRAMES - 1))
            im.paste(strip_im.crop((0, i * h, w, (i + 1) * h)), (x, y), strip_im.crop((0, i * h, w, (i + 1) * h)))
            if s.get("value_label"):
                d = ImageDraw.Draw(im); d.text((x + w - 2, y + 5), disp, font=font(10), fill=CYAN + (255,), anchor="rm")
        elif k in ("toggle", "trigger"):
            on = norm > .5; art = ART[s["render"][1] if on else s["render"][2]]
            im.paste(art, (x, y), art)
        elif k == "lane":
            if round(norm * 3) == s["seg"]:
                d.rectangle([x, y, x + w - 1, y + h - 1], outline=CYAN + (255,), width=2)
        elif k == "radio":
            n = s["nseg"]; cur = round(max(0, min(1, norm)) * (n - 1)) if n > 1 else 0
            if s.get("render") and s["render"][0] == "radio1":
                art = ART[s["render"][1] if cur == s["seg"] else s["render"][2]]; im.paste(art, (x, y), art)
            else:
                for i, (sx, sy, sw, sh, on, off) in enumerate(s["segs"]):
                    art = ART[on if i == cur else off]; im.paste(art, (x + sx, y + sy), art)
        elif s.get("render") and s["render"][0] == "label":
            _, b, col, fh = s["render"]
            text_c(d, x + b[0] + b[2]/2, y + b[1] + b[3]/2, disp, fh, col, True)
        elif s.get("render") and s["render"][0] == "field":
            _, art, vb, col, fh = s["render"]
            a = ART[art]; im.paste(a, (x, y), a); d = ImageDraw.Draw(im)
            t, z = fit(disp, vb[2] - 4, fh)
            text_c(d, x + vb[0] + vb[2]/2, y + vb[1] + vb[3]/2, t, z, col)
    im.convert("RGB").save(os.path.join(COMP, f"ominous-{page}.png"))

if __name__ == "__main__":
    main()
