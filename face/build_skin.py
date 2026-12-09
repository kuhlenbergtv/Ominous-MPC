#!/usr/bin/env python3
"""TETRA — 13-tab MPC skin generator (Phase 1 skin line).

Face: the Wallace-approved 1:1 composites (~/workspace/tetra-face/) extended
to all 13 tabs of ~/workspace/omnisphere-study/DESIGN.md s.3 — reference
header reproduced (TETRA in the product-name seat, AC3 chrome diamond in the
brand seat), NOT the fleet AC3 header. Rendered 4x (5120x2512), Lanczos
downscale to 1280x628. All values drawn at the engine's TRUE frozen defaults
(design/params_index.json + vst/params.json): patch 001 is the frozen
surface's own option 0 of Now Patch.

Binding law: every one of the 566 frozen parameters has exactly ONE primary
control (asserted below); a control binds exactly one parameter. Three tabs
are alternate views the design itself mandates and re-bind a small named set
as duplicates (flagged dup=True, listed in controls.json): MIXER (strip
params), BROWSE (patch/category/type + globals strip), ORB/ARP (macro and
layer-level fill so every Q-Link page is full of on-page controls).
Q-Links: one page per tab/sub-page, 16 slots, reading order
(left->right, top->bottom) of that page's controls, on-page params only.
qlinkBoundsData zeroed on every tab, Focus outlines zeroed, no Generic Knob
Overlay / Show Overlay anywhere. Browser tile = true centre crop of MAIN.
"""
import json, math, os
import numpy as np
from PIL import Image, ImageDraw, ImageFont, ImageFilter

S = 4; W1, H1 = 1280, 628; W, H = W1 * S, H1 * S
OUT = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(OUT, "..")
SKIN = os.path.join(OUT, "Plugin Skins")
os.makedirs(os.path.join(SKIN, "browser_images"), exist_ok=True)
os.makedirs(os.path.join(OUT, "composites"), exist_ok=True)

PJ = {p["key"]: p for p in json.load(open(os.path.join(ROOT, "vst", "params.json")))["params"]}
PI = json.load(open(os.path.join(ROOT, "design", "params_index.json")))
IDX = {k: v["index"] for k, v in PI.items()}
PATCH0 = PJ["now_patch"]["options"][0]          # frozen default patch 001 name
CAT0 = PJ["now_category"]["options"][0]

FD = "/usr/share/fonts/truetype/liberation"
def font(bold, px, italic=False):
    n = "LiberationSans-%s.ttf" % ("BoldItalic" if italic and bold else
        "Italic" if italic else "Bold" if bold else "Regular")
    return ImageFont.truetype(os.path.join(FD, n), int(px * S))
FB = lambda p: font(True, p); FS = lambda p: font(False, p); FI = lambda p: font(False, p, True)

# palette — the approved composites' dark slate window
BG_T = (40, 47, 55); BG_B = (21, 26, 31); PANEL = (49, 57, 66); PANEL_D = (40, 47, 55)
EDGE_T = (82, 93, 105); BORDER = (10, 13, 16); WELL = (24, 29, 35)
TXT = (219, 225, 231); DIM = (146, 156, 166); FAINT = (104, 113, 123); VAL = (243, 246, 248)
GREEN = (141, 198, 63); AMBER = (232, 176, 75); BTN = (58, 67, 76); BTN_A = (96, 108, 120)
HDR = (52, 60, 69); SKY = (120, 180, 230); VIOLET = (178, 152, 235)

def frac_of(key):
    p = PJ[key]
    if "options" in p: return 0.0
    return (p["default"] - p["min"]) / (p["max"] - p["min"]) if p["max"] > p["min"] else 0.5
def idx_of(key):
    p = PJ[key]
    if "options" in p: return int(p["default"])
    return int(p["default"] - p["min"])
def frames_of(key):
    p = PJ[key]
    if "options" in p: return len(p["options"])
    if float(p["max"]) == int(p["max"]) and "display" in p: return int(p["max"] - p["min"]) + 1
    return 128
def disp_of(key):
    """Host-style display string at the frozen default."""
    p = PJ[key]
    if "options" in p: return p["options"][int(p["default"])]
    if "display" in p: return str(int(p["default"]))
    v = frac_of(key)
    return "%d" % round(v * 100) if PI[key].get("unit") in ("%",) else "%.2f" % v

# ---------------------------------------------------------------- registry
CONTROLS = []
def add(tab, sub, key, typ, cx, cy, w, h, dup=False):
    e = dict(tab=tab, sub=sub, key=key, param=IDX[key], type=typ, cx=cx, cy=cy, w=w, h=h, dup=dup)
    e["bounds"] = [int(round(cx - w / 2)), int(round(cy - h / 2)), int(w), int(h)]
    e["frac"] = frac_of(key); e["idx"] = idx_of(key)
    CONTROLS.append(e); return e

def L(n): return "l%d_" % n
LAYERS = [1, 2, 3, 4]

# MAIN — primaries: patch, macros, master, layer modes + levels
add("MAIN", 0, "now_patch", "plate", 127, 205, 222, 46)
add("MAIN", 0, "now_category", "selector", 127, 104, 222, 30, dup=True)
add("MAIN", 0, "now_type", "selector", 127, 140, 222, 30, dup=True)
add("MAIN", 0, "master_volume", "knob", 1128, 28, 30, 30)
for i, k in enumerate(["macro_tone", "macro_ambience", "macro_filter",
                       "macro_envelope", "macro_vibrato", "macro_unison"]):
    add("MAIN", 0, k, "knob", 348 + i * 156, 224, 66, 66)
for i, n in enumerate(LAYERS):
    add("MAIN", 0, L(n) + "osc_mode", "selector", 262 + i * 255 + 100, 352, 180, 24, dup=True)
    add("MAIN", 0, L(n) + "level", "hslider", 262 + i * 255 + 121, 400, 211, 20, dup=True)
add("MAIN", 0, "master_cutoff", "knob", 560, 572, 48, 48)
add("MAIN", 0, "master_res", "knob", 760, 572, 48, 48)

# ORB — primaries: orb_*; fill: macros + layer levels (dup, Q-Link page fill)
add("ORB", 0, "orb_x", "hslider", 430, 566, 380, 24)
add("ORB", 0, "orb_y", "vslider", 660, 330, 24, 380)
add("ORB", 0, "orb_depth", "knob", 1010, 150, 56, 56)
add("ORB", 0, "orb_inertia", "knob", 1096, 150, 56, 56)
add("ORB", 0, "orb_attractor", "selector", 1190, 150, 110, 30)
add("ORB", 0, "orb_attractor_rate", "knob", 1190, 236, 56, 56)
for i, k in enumerate(["macro_tone", "macro_ambience", "macro_filter",
                       "macro_envelope", "macro_vibrato", "macro_unison"]):
    add("ORB", 0, k, "knob", 730 + i * 88, 470, 52, 52, dup=True)
for i, n in enumerate(LAYERS):
    add("ORB", 0, L(n) + "level", "knob", 730 + i * 88, 566, 52, 52, dup=True)

# LAYER — 4 sub-pages (A=0..D=3), the A.B.C.D selector is the sub-page seat
for s, n in enumerate(LAYERS):
    p = L(n)
    add("LAYER", s, p + "osc_mode", "selector", 378, 154, 200, 28)
    add("LAYER", s, p + "wavetable", "selector", 428, 193, 300, 30)
    add("LAYER", s, p + "soundsource", "selector", 428, 229, 300, 30)
    add("LAYER", s, p + "coarse_tune", "stepper", 640, 190, 44, 44)
    add("LAYER", s, p + "fine_tune", "knob", 640, 256, 44, 44)
    add("LAYER", s, p + "osc_level", "knob", 716, 190, 44, 44)
    add("LAYER", s, p + "wt_position", "knob", 716, 256, 44, 44)
    add("LAYER", s, p + "f1_type", "selector", 900, 154, 220, 28)
    add("LAYER", s, p + "f1_cutoff", "knob", 850, 226, 60, 60)
    add("LAYER", s, p + "f1_res", "knob", 962, 226, 60, 60)
    add("LAYER", s, p + "f1_env_amt", "knob", 1074, 226, 60, 60)
    add("LAYER", s, p + "f1_key_track", "knob", 1186, 226, 60, 60)
    for j, suf in enumerate(["amp_attack", "amp_decay", "amp_sustain", "amp_release"]):
        add("LAYER", s, p + suf, "vslider", 330 + j * 84, 404, 26, 74)
    add("LAYER", s, p + "amp_vel_amt", "knob", 700, 404, 52, 52)
    add("LAYER", s, p + "level", "hslider", 940, 356, 300, 22)
    add("LAYER", s, p + "pan", "knob", 830, 430, 52, 52)
    add("LAYER", s, p + "mute", "selector", 950, 430, 110, 30)
    add("LAYER", s, p + "solo", "selector", 1075, 430, 110, 30)
    add("LAYER", s, p + "send_verb", "knob", 1160, 430, 52, 52)
    add("LAYER", s, p + "send_delay", "knob", 1230, 430, 52, 52)

# OSC — 2 sub-pages (A+B, C+D), 34 primaries per layer
for s in range(2):
    for r, n in enumerate(LAYERS[s * 2:(s + 1) * 2]):
        p = L(n); y0 = 96 + r * 264
        row1 = ["granular_on", "grain_density", "grain_size", "grain_position", "grain_spread",
                "grain_pitch_jit", "fm_amount", "fm_ratio", "ring_amount", "waveshape_amt",
                "waveshape_type", "timbre_shift", "freq_shift", "unison_voices",
                "unison_detune", "unison_mix", "phase_scatter"]
        for j, suf in enumerate(row1):
            t = "knob" if PI[p + suf]["kind"] == "float" else "stepper"
            add("OSC", s, p + suf, t, 66 + j * 70, y0 + 62, 52, 52)
        add("OSC", s, p + "harmonia_on", "selector", 110, y0 + 140, 140, 28)
        for i in range(4):
            for j, suf in enumerate(["interval", "level", "detune"]):
                add("OSC", s, p + "harm_%d_%s" % (i + 1, suf), "stepper" if suf == "interval" else "knob",
                    240 + i * 258 + j * 62, y0 + 138, 40, 40)
        for j, suf in enumerate(["glide_time", "glide_curve", "bend_up", "bend_down"]):
            t = "knob" if PI[p + suf]["kind"] == "float" else "stepper"
            add("OSC", s, p + suf, t, 240 + j * 70, y0 + 210, 44, 44)

# FILTER — per layer: f2 + routing/mix/saturate (f1 lives on LAYER)
for i, n in enumerate(LAYERS):
    p = L(n); x0 = 16 + (i % 2) * 632; y0 = 76 + (i // 2) * 272
    add("FILTER", 0, p + "f2_type", "selector", x0 + 150, y0 + 44, 240, 30)
    add("FILTER", 0, p + "f2_cutoff", "knob", x0 + 90, y0 + 140, 72, 72)
    add("FILTER", 0, p + "f2_res", "knob", x0 + 200, y0 + 140, 72, 72)
    add("FILTER", 0, p + "filter_routing", "selector", x0 + 330, y0 + 140, 150, 30)
    add("FILTER", 0, p + "filter_mix", "knob", x0 + 460, y0 + 140, 64, 64)
    add("FILTER", 0, p + "filter_saturate", "knob", x0 + 560, y0 + 140, 64, 64)

# ENV — per-layer filter envs (top) + 4 mod envs (bottom)
for i, n in enumerate(LAYERS):
    p = L(n); x0 = 16 + i * 316
    for j, suf in enumerate(["fenv_attack", "fenv_decay", "fenv_sustain", "fenv_release"]):
        add("ENV", 0, p + suf, "vslider", x0 + 52 + j * 66, 190, 26, 84)
for i in range(4):
    p = "modenv_%d_" % (i + 1); x0 = 16 + i * 316
    for j, suf in enumerate(["attack", "decay", "sustain", "release"]):
        add("ENV", 0, p + suf, "knob", x0 + 44 + j * 72, 420, 52, 52)
    add("ENV", 0, p + "loop", "selector", x0 + 80, 500, 130, 28)
    add("ENV", 0, p + "chaos", "knob", x0 + 190, 500, 44, 44)
    add("ENV", 0, p + "amount", "knob", x0 + 262, 500, 44, 44)

# MOD — 2 sub-pages: matrix slots 1-12 / 13-24 + LFOs 1-3 / 4-6
for s in range(2):
    for r in range(12):
        p = "mod_%02d_" % (s * 12 + r + 1); y = 108 + r * 40
        add("MOD", s, p + "source", "selector", 130, y, 190, 28)
        add("MOD", s, p + "target", "selector", 330, y, 190, 28)
        add("MOD", s, p + "amount", "knob", 480, y, 36, 36)
        add("MOD", s, p + "invert", "selector", 580, y, 90, 26)
        add("MOD", s, p + "smooth", "knob", 672, y, 36, 36)
    for r in range(3):
        p = "lfo_%d_" % (s * 3 + r + 1); y0 = 108 + r * 168
        add("MOD", s, p + "shape", "selector", 830, y0 + 20, 170, 28)
        for j, suf in enumerate(["rate", "rate_sync", "delay", "fade", "amount"]):
            t = "knob" if PI[p + suf]["kind"] == "float" else "stepper"
            add("MOD", s, p + suf, t, 760 + j * 100, y0 + 84, 48, 48)

# QUAD — stack-slot zone grid (the design's zone lanes; zones are stack state)
for i in range(4):
    p = "stack_%d_" % (i + 1); y = 140 + i * 118
    add("QUAD", 0, p + "level", "knob", 70, y, 56, 56)
    add("QUAD", 0, p + "pan", "knob", 150, y, 56, 56)
    add("QUAD", 0, p + "fade", "knob", 230, y, 56, 56)
    add("QUAD", 0, p + "key_lo", "stepper", 420, y - 26, 52, 52)
    add("QUAD", 0, p + "key_hi", "stepper", 560, y - 26, 52, 52)
    add("QUAD", 0, p + "vel_lo", "stepper", 420, y + 30, 52, 52)
    add("QUAD", 0, p + "vel_hi", "stepper", 560, y + 30, 52, 52)

# FX — 6-slot rack + send buses
for i in range(6):
    p = "fx_%d_" % (i + 1); x0 = 16 + (i % 3) * 424; y0 = 76 + (i // 3) * 218
    add("FX", 0, p + "type", "selector", x0 + 130, y0 + 40, 220, 30)
    add("FX", 0, p + "mix", "knob", x0 + 330, y0 + 40, 52, 52)
    for j in range(4):
        add("FX", 0, p + "param_%d" % (j + 1), "knob", x0 + 60 + j * 100, y0 + 130, 56, 56)
add("FX", 0, "send_verb_level", "knob", 480, 566, 56, 56)
add("FX", 0, "send_delay_level", "knob", 800, 566, 56, 56)

# ARP — 11 primaries + macro fill row (dup)
add("ARP", 0, "arp_on", "selector", 90, 110, 130, 30)
add("ARP", 0, "arp_mode", "selector", 260, 110, 170, 30)
add("ARP", 0, "arp_rate", "selector", 450, 110, 170, 30)
add("ARP", 0, "arp_octaves", "stepper", 580, 110, 52, 52)
add("ARP", 0, "arp_swing", "knob", 700, 110, 56, 56)
add("ARP", 0, "arp_gate", "knob", 800, 110, 56, 56)
add("ARP", 0, "arp_step_select", "stepper", 420, 330, 64, 64)
add("ARP", 0, "arp_step_vel", "vslider", 560, 330, 28, 110)
add("ARP", 0, "arp_step_len", "vslider", 660, 330, 28, 110)
add("ARP", 0, "arp_step_transpose", "stepper", 790, 330, 56, 56)
add("ARP", 0, "arp_step_tie", "selector", 920, 330, 120, 30)
for i, k in enumerate(["macro_tone", "macro_ambience", "macro_filter",
                       "macro_envelope", "macro_vibrato", "macro_unison"]):
    add("ARP", 0, k, "knob", 300 + i * 120, 540, 52, 52, dup=True)

# STACK — live/stack selectors + 4-slot master rack (zones live on QUAD)
add("STACK", 0, "live_slot", "stepper", 170, 110, 56, 56)
add("STACK", 0, "stack_slot_select", "stepper", 420, 110, 56, 56)
add("STACK", 0, "stack_patch_step", "stepper", 540, 110, 56, 56)
for i in range(4):
    p = "mst_%d_" % (i + 1); x0 = 16 + i * 316
    add("STACK", 0, p + "type", "selector", x0 + 110, 330, 190, 30)
    add("STACK", 0, p + "mix", "knob", x0 + 262, 330, 52, 52)
    add("STACK", 0, p + "param_1", "knob", x0 + 70, 440, 56, 56)
    add("STACK", 0, p + "param_2", "knob", x0 + 190, 440, 56, 56)

# MIXER — alternate view (all dup): 4 layer strips + 4 stack strips
for i, n in enumerate(LAYERS):
    p = L(n); cx = 90 + i * 160
    add("MIXER", 0, p + "level", "vslider", cx, 250, 30, 150, dup=True)
    add("MIXER", 0, p + "pan", "knob", cx, 390, 52, 52, dup=True)
    add("MIXER", 0, p + "mute", "selector", cx, 460, 110, 28, dup=True)
    add("MIXER", 0, p + "solo", "selector", cx, 496, 110, 28, dup=True)
    add("MIXER", 0, p + "send_verb", "knob", cx - 30, 560, 44, 44, dup=True)
    add("MIXER", 0, p + "send_delay", "knob", cx + 30, 560, 44, 44, dup=True)
for i in range(4):
    p = "stack_%d_" % (i + 1); cx = 730 + i * 140
    add("MIXER", 0, p + "level", "vslider", cx, 250, 30, 150, dup=True)
    add("MIXER", 0, p + "pan", "knob", cx, 390, 52, 52, dup=True)

# BROWSE — primaries: category + type; list plate + globals strip (dup)
add("BROWSE", 0, "now_category", "selector", 150, 120, 260, 34)
add("BROWSE", 0, "now_type", "selector", 150, 170, 260, 34)
add("BROWSE", 0, "now_patch", "plate", 650, 300, 680, 380, dup=True)
for i, k in enumerate(["macro_tone", "macro_ambience", "macro_filter",
                       "macro_envelope", "macro_vibrato", "macro_unison"]):
    add("BROWSE", 0, k, "knob", 90 + i * 62, 536, 48, 48, dup=True)
add("BROWSE", 0, "master_volume", "knob", 520, 536, 48, 48, dup=True)
add("BROWSE", 0, "master_cutoff", "knob", 90, 596, 44, 44, dup=True)
add("BROWSE", 0, "master_res", "knob", 160, 596, 44, 44, dup=True)
for i, n in enumerate(LAYERS):
    add("BROWSE", 0, L(n) + "level", "knob", 260 + i * 70, 596, 44, 44, dup=True)

# ---- coverage law: every frozen param has exactly one primary control
prim = [e for e in CONTROLS if not e["dup"]]
assert len(prim) == 566, "primary controls: %d" % len(prim)
assert sorted(e["param"] for e in prim) == list(range(566)), "coverage gap/dup"
pertab = {}
for e in CONTROLS:
    k = (e["tab"], e["sub"], e["param"])
    assert k not in pertab, "param twice on one page: %s" % (k,)
    pertab[k] = 1
print("registry OK: %d controls, 566 primaries, coverage exact" % len(CONTROLS))

# ---------------------------------------------------------------- sprites
def _smooth(x, a, b):
    t = np.clip((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t)
def knob_base_4x(frame1x):
    F = int(frame1x * S); R = F // 2; y, x = np.mgrid[0:F, 0:F]; rr = (frame1x / 2 - 5) * S
    dx = (x - R) / rr; dy = (y - R) / rr; rho = np.sqrt(dx ** 2 + dy ** 2); theta = np.arctan2(dy, dx)
    side_t = _smooth(rho, 0.76, 1.0)[..., None]
    face = np.array([62, 68, 80], float)[None, None, :]; side = np.array([24, 28, 34], float)[None, None, :]
    b = face * (1 - side_t) + side * side_t
    radial = (1.05 - 0.11 * rho ** 2) * (1 - side_t[..., 0]) + side_t[..., 0]
    flute = 1 + 0.14 * np.sin(theta * 36) * _smooth(rho, 0.74, 0.92)
    sheen = 1 + 0.10 * np.exp(-(((dx + 0.30) ** 2) / 0.34 + ((dy + 0.42) ** 2) / 0.26)) * (1 - side_t[..., 0])
    ring = 1 - 0.13 * _smooth(rho, 0.735, 0.765) * (1 - _smooth(rho, 0.765, 0.80)); rim = 1 - 0.18 * _smooth(rho, 0.94, 1.0)
    rgb = np.clip(b * (radial * flute * sheen * ring * rim)[..., None], 0, 255)
    alpha = np.clip((1.0 - rho) * rr * 0.8, 0, 1) * 255
    im = Image.fromarray(np.dstack([rgb, alpha[..., None]]).astype(np.uint8), "RGBA")
    dd = ImageDraw.Draw(im, "RGBA"); cr = rr * 0.075
    dd.ellipse([R - cr, R - cr, R + cr, R + cr], fill=(18, 20, 24, 255))
    return im
_base_cache = {}
def knob_frame(frame1x, angle_deg):
    if frame1x not in _base_cache:
        base = knob_base_4x(frame1x); F = base.size[0]; R = F // 2; rr = (frame1x / 2 - 5) * S
        sh = Image.new("RGBA", (F, F), (0, 0, 0, 0))
        ImageDraw.Draw(sh).ellipse([R - rr + 0.12 * rr, R - rr * 0.86 + 0.16 * rr, R + rr + 0.12 * rr, R + rr * 0.90 + 0.16 * rr], fill=(0, 0, 0, 90))
        sh = sh.filter(ImageFilter.GaussianBlur(0.10 * rr))
        fr0 = Image.new("RGBA", (F, F), (0, 0, 0, 0)); fr0.alpha_composite(sh); fr0.alpha_composite(base)
        _base_cache[frame1x] = fr0
    fr = _base_cache[frame1x].copy(); F = fr.size[0]; R = F // 2; rr = (frame1x / 2 - 5) * S
    mk = Image.new("RGBA", (F, F), (0, 0, 0, 0)); md = ImageDraw.Draw(mk); a = math.radians(angle_deg)
    mx, my = R + rr * 0.80 * math.sin(a), R - rr * 0.80 * math.cos(a)
    ix, iy = R + rr * 0.10 * math.sin(a), R - rr * 0.10 * math.cos(a)
    md.line([ix, iy, mx, my], fill=(240, 244, 250, 255), width=max(2, int(rr * 0.105)))
    fr.alpha_composite(mk)
    return fr.resize((frame1x, frame1x), Image.LANCZOS)
def vslider_frame(w, h, frac):
    im = Image.new("RGBA", (w, h), (0, 0, 0, 0)); dd = ImageDraw.Draw(im, "RGBA")
    dd.rounded_rectangle([w // 2 - 2, 4, w // 2 + 2, h - 4], radius=2, fill=(22, 26, 31, 255))
    ty = int(8 + (h - 16) * (1 - frac)); dd.rounded_rectangle([2, ty, w - 2, ty + 10], radius=3, fill=(120, 130, 140, 255), outline=(16, 19, 23, 255))
    dd.line([4, ty + 5, w - 4, ty + 5], fill=(240, 244, 250, 255), width=2)
    return im
def hslider_frame(w, h, frac):
    im = Image.new("RGBA", (w, h), (0, 0, 0, 0)); dd = ImageDraw.Draw(im, "RGBA")
    dd.rounded_rectangle([4, h // 2 - 3, w - 4, h // 2 + 3], radius=3, fill=(22, 26, 31, 255))
    fw = 4 + (w - 8) * frac
    if fw > 13:
        dd.rounded_rectangle([4, h // 2 - 3, fw, h // 2 + 3], radius=3, fill=GREEN + (255,))
    elif fw > 5:
        dd.rectangle([4, h // 2 - 3, fw, h // 2 + 3], fill=GREEN + (255,))
    hx = int(8 + (w - 16) * frac)
    dd.rounded_rectangle([hx - 6, 1, hx + 6, h - 1], radius=3, fill=(120, 130, 140, 255), outline=(16, 19, 23, 255))
    dd.line([hx, 3, hx, h - 3], fill=(30, 35, 40, 255), width=2)
    return im

def save(im, name):
    im.save(os.path.join(SKIN, name)); return name
strip_cache = {}
def knob_strip(frame, n):
    key = ("knob", frame, n)
    if key in strip_cache: return strip_cache[key]
    frames = [knob_frame(frame, -135 + 270 * i / max(1, n - 1)) for i in range(n)]
    strip = Image.new("RGBA", (frame, frame * n))
    for i, f in enumerate(frames): strip.alpha_composite(f, (0, i * frame))
    name = save(strip, "ch_knob_%d_f%d.png" % (frame, n)); strip_cache[key] = (name, n); return strip_cache[key]
def slider_strip(w, h, horiz):
    key = ("slider", w, h, horiz)
    if key in strip_cache: return strip_cache[key]
    N = 128; strip = Image.new("RGBA", (w, h * N))
    for i in range(N):
        fr = hslider_frame(w, h, i / (N - 1)) if horiz else vslider_frame(w, h, i / (N - 1))
        strip.alpha_composite(fr, (0, i * h))
    name = save(strip, "ch_slider_%dx%d_f%d.png" % (w, h, N)); strip_cache[key] = (name, N); return strip_cache[key]
def selector_strip(w, h, key):
    ck = ("sel", w, h, key)
    if ck in strip_cache: return strip_cache[ck]
    opts = PJ[key]["options"]; n = len(opts)
    strip = Image.new("RGBA", (w, h * n))
    for idx, lab in enumerate(opts):
        fr = Image.new("RGBA", (w, h), WELL + (255,)); fd = ImageDraw.Draw(fr, "RGBA")
        fd.rounded_rectangle([0, 0, w - 1, h - 1], radius=5, outline=(10, 13, 16, 255), width=1)
        fd.line([5, 1, w - 5, 1], fill=(255, 255, 255, 30))
        txt = lab if len(lab) <= 24 else lab[:23] + "…"
        fnt = ImageFont.truetype(os.path.join(FD, "LiberationSans-Bold.ttf"), max(9, int(h * 0.44)))
        fd.text((w / 2, h / 2), txt, font=fnt, fill=VAL + (255,), anchor="mm")
        strip.alpha_composite(fr, (0, idx * h))
    name = save(strip, "ch_sel_%dx%d_f%d_%s.png" % (w, h, n, key[:18])); strip_cache[ck] = (name, n); return strip_cache[ck]

for e in CONTROLS:
    if e["type"] == "knob": e["strip"], e["frames"] = knob_strip(int(e["w"]), 128)
    elif e["type"] == "stepper": e["strip"], e["frames"] = knob_strip(int(e["w"]), frames_of(e["key"]))
    elif e["type"] == "selector": e["strip"], e["frames"] = selector_strip(int(e["w"]), int(e["h"]), e["key"])
    elif e["type"] == "vslider": e["strip"], e["frames"] = slider_strip(int(e["w"]), int(e["h"]), False)
    elif e["type"] == "hslider": e["strip"], e["frames"] = slider_strip(int(e["w"]), int(e["h"]), True)
    elif e["type"] == "plate":
        plate = Image.new("RGBA", (int(e["w"]), int(e["h"])), (0, 0, 0, 0)); pd = ImageDraw.Draw(plate, "RGBA")
        pd.rounded_rectangle([0, 0, e["w"] - 1, e["h"] - 1], radius=6, fill=WELL + (255,), outline=(10, 13, 16, 255))
        e["strip"] = save(plate, "ch_plate_%dx%d.png" % (e["w"], e["h"])); e["frames"] = 1
print("strips built:", len(strip_cache) + 2)

# ---------------------------------------------------------------- face drawing
def vgrad():
    t = np.linspace(0, 1, H1, dtype=np.float32)[:, None, None]
    top = np.array(BG_T, dtype=np.float32)[None, None, :]; bot = np.array(BG_B, dtype=np.float32)[None, None, :]
    arr = (top * (1 - t) + bot * t).astype(np.uint8)
    return Image.fromarray(np.repeat(arr, W1, axis=1), "RGB").resize((W, H), Image.BILINEAR).convert("RGBA")

class Pen:
    def __init__(self, img): self.img = img; self.d = ImageDraw.Draw(img, "RGBA")
    def xy(self, *a): return [v * S for v in a]
    def panel(self, x, y, w, h, fill=PANEL, r=7):
        d = self.d
        d.rounded_rectangle(self.xy(x + 1.5, y + 2.5, x + w + 1.5, y + h + 2.5), radius=r * S, fill=(0, 0, 0, 110))
        d.rounded_rectangle(self.xy(x, y, x + w, y + h), radius=r * S, fill=fill + (255,), outline=BORDER + (255,), width=S)
        d.line(self.xy(x + r, y + 1, x + w - r, y + 1), fill=EDGE_T + (200,), width=S)
    def well(self, x, y, w, h, r=5):
        self.d.rounded_rectangle(self.xy(x, y, x + w, y + h), radius=r * S, fill=WELL + (255,), outline=BORDER + (255,), width=S)
    def text(self, x, y, s, px=13, fill=TXT, bold=False, italic=False, anchor="la", spacing=0):
        d = self.d; f = font(bold, px, italic)
        if spacing:
            cx = x * S
            for ch in s:
                d.text((cx, y * S), ch, font=f, fill=fill + (255,), anchor="la")
                cx += d.textlength(ch, font=f) + spacing * S
            return
        d.text((x * S, y * S), s, font=f, fill=fill + (255,), anchor=anchor)
    def led(self, cx, cy, r, on=True):
        d = self.d; c = GREEN if on else (70, 78, 86)
        d.ellipse(self.xy(cx - r, cy - r, cx + r, cy + r), fill=c + (255,), outline=(0, 0, 0, 160), width=S)
    def diamond(self, cx, cy, r):
        d = self.d
        d.polygon([(a * S, b * S) for a, b in [(cx, cy - r), (cx + r, cy), (cx, cy + r), (cx - r, cy)]], fill=(196, 204, 212))
        d.polygon([(a * S, b * S) for a, b in [(cx, cy - r * .78), (cx + r * .78, cy), (cx, cy + r * .78), (cx - r * .78, cy)]], fill=(12, 14, 17))
        self.text(cx, cy - r * 0.42, "A", r * 0.92, (226, 232, 238), bold=True, anchor="ma")
    def header(self, tabname):
        d = self.d
        d.rectangle(self.xy(0, 0, 1280, 54), fill=HDR + (255,))
        d.line(self.xy(0, 54, 1280, 54), fill=(12, 15, 18, 255), width=S)
        self.diamond(30, 27, 17)
        self.text(58, 15, "TETRA", 21, VAL, bold=True, spacing=3)
        self.text(58, 38, "AC3 TECHNOLOGIES", 7.5, FAINT, bold=True, spacing=1.6)
        self.text(640, 17, tabname, 15, TXT, bold=True, anchor="ma", spacing=2)
        self.text(640, 38, PATCH0, 10.5, DIM, anchor="ma")
        for i, (lab, on) in enumerate([("LIVE", False), ("STACK", False)]):
            x = 880 + i * 62
            self.led(x + 7, 24, 4.5, on=on)
            self.text(x + 16, 17, lab, 10.5, DIM, bold=True)
        if tabname != "MAIN":
            self.text(1270, 17, "MASTER VOLUME", 7.5, FAINT, bold=True, anchor="ra")

SHORT = {}
def short_label(key):
    if key in SHORT: return SHORT[key]
    n = PI[key]["name"]
    for pre in ("L1 ", "L2 ", "L3 ", "L4 "):
        if n.startswith(pre): n = n[3:]; break
    return n.upper()[:22]

def draw_face(tab, sub):
    img = vgrad(); p = Pen(img)
    p.header(tab)
    ctrls = [e for e in CONTROLS if e["tab"] == tab and e["sub"] == sub]
    # generic section panels behind control clusters (visual only)
    if tab == "MAIN":
        p.panel(6, 60, 242, 562, fill=PANEL_D)
        p.text(18, 70, "DIRECTORY", 8.5, FAINT, bold=True, spacing=1.2)
        p.text(18, 240, "PATCH", 8.5, FAINT, bold=True, spacing=1.2)
        p.text(18, 262, "001  " + PATCH0, 12, VAL, bold=True)
        p.text(18, 600, "1,200 patches - 14 categories", 10, FAINT)
        p.text(264, 76, PATCH0, 27, VAL, bold=True)
        p.text(264, 116, "by AC3 Technologies  -  frozen default patch (Init values)", 12, DIM, italic=True)
        p.panel(262, 172, 1008, 118); p.text(278, 182, "ADAPTIVE GLOBAL CONTROLS", 9, FAINT, bold=True, spacing=1.4)
        for i in range(4):
            x = 262 + i * 255; p.panel(x, 302, 243, 122)
            p.text(x + 16, 314, "LAYER %s" % "ABCD"[i], 14, VAL, bold=True)
            p.led(x + 221, 322, 6, on=True)
        p.panel(262, 436, 1008, 96)
        p.text(278, 448, "PATCH NOTES", 9, FAINT, bold=True, spacing=1.4)
        p.text(278, 470, "Four layers, one patch. Macros, layer modes and levels above are live controls;", 12.5, DIM)
        p.text(278, 492, "every other page of this patch is one tab away.", 12.5, DIM)
        p.panel(262, 542, 1008, 80); p.text(278, 552, "MASTER FILTER", 9.5, FAINT, bold=True, spacing=1.4)
    elif tab == "LAYER":
        p.panel(6, 60, 242, 562, fill=PANEL_D)
        p.text(18, 70, "PATCH", 8.5, FAINT, bold=True, spacing=1.2)
        p.text(18, 92, PATCH0, 12.5, VAL, bold=True)
        p.text(18, 120, CAT0, 11, DIM)
        p.text(18, 600, "Layer page %s of A-D" % "ABCD"[sub], 10, FAINT)
        # A.B.C.D selector seat (the sub-page buttons live here in the skin)
        for i, lab in enumerate("ABCD"):
            x = 262 + i * 126
            p.d.rounded_rectangle(p.xy(x, 62, x + 118, 94), radius=16 * S,
                                  fill=(BTN_A if i == sub else BTN) + (255,), outline=BORDER + (255,), width=S)
            p.text(x + 59, 70, lab, 13, VAL if i == sub else DIM, bold=True, anchor="ma")
        p.panel(262, 106, 500, 196); p.text(278, 116, "OSCILLATOR - LAYER %s" % "ABCD"[sub], 9.5, FAINT, bold=True, spacing=1.4)
        p.panel(774, 106, 496, 196); p.text(790, 116, "FILTER 1 - LAYER %s" % "ABCD"[sub], 9.5, FAINT, bold=True, spacing=1.4)
        p.panel(262, 314, 500, 168); p.text(278, 324, "AMP ENVELOPE - LAYER %s" % "ABCD"[sub], 9.5, FAINT, bold=True, spacing=1.4)
        p.panel(774, 314, 496, 168); p.text(790, 324, "LAYER STRIP %s" % "ABCD"[sub], 9.5, FAINT, bold=True, spacing=1.4)
    else:
        p.panel(14, 66, 1252, 548)
        if tab == "ORB":
            p.d.ellipse(p.xy(240, 110, 620, 490), outline=EDGE_T + (255,), width=2 * S)
            p.d.ellipse(p.xy(330, 200, 530, 400), outline=(66, 75, 86, 255), width=S)
            p.led(430, 300, 9, on=True)
            p.text(430, 516, "ORB PAD - X below, Y at right (both live controls)", 11, DIM, anchor="ma")
        if tab == "ARP":
            for i in range(32):
                x = 60 + i * 36
                p.d.rectangle(p.xy(x, 470 - 60, x + 22, 470), fill=(74, 96, 58, 255))
                p.d.rectangle(p.xy(x, 410, x + 22, 470), fill=GREEN + (160,))
            p.text(60, 486, "32 STEPS - editor at centre edits the selected step (Step Select)", 11, DIM)
        if tab == "QUAD":
            for i in range(4):
                y = 140 + i * 118
                p.d.rounded_rectangle(p.xy(300, y - 44, 1240, y - 20), radius=4 * S, fill=WELL + (255,))
                p.d.rectangle(p.xy(300 + (i * 90) % 300, y - 44, 900 - i * 60, y - 20), fill=(74, 96, 58, 255))
                p.text(310, y + 62, "LANE %s - key range bar above; velocity row below" % "1234"[i], 10, FAINT)
        if tab == "BROWSE":
            p.text(330, 92, "PATCH LIST - big knob scrolls the plate at centre; category/type at left", 12, DIM)
            p.text(30, 216, "IN CATEGORY (first entries)", 9, FAINT, bold=True, spacing=1.0)
            for i, nm in enumerate(PJ["now_patch"]["options"][:6]):
                yy = 244 + i * 34
                p.text(30, yy, "%03d  %s" % (i + 1, nm[:24]), 11.5, VAL if i == 0 else DIM, bold=(i == 0))
    # paste control frames at frozen defaults + labels
    for e in ctrls:
        x, y, w, h = e["bounds"]
        strip = Image.open(os.path.join(SKIN, e["strip"]))
        if e["type"] == "plate":
            fr = strip.resize((w * S, h * S), Image.LANCZOS); img.alpha_composite(fr, (x * S, y * S))
            p.text(x + w / 2, y + h / 2 - 8, disp_of(e["key"])[:26], 13, VAL, bold=True, anchor="ma")
            continue
        idx = int(round(e["frac"] * (e["frames"] - 1))) if e["type"] in ("knob", "vslider", "hslider") else int(e["idx"])
        idx = max(0, min(e["frames"] - 1, idx))
        fr = strip.crop((0, idx * h, w, (idx + 1) * h)).resize((w * S, h * S), Image.LANCZOS)
        img.alpha_composite(fr, (x * S, y * S))
        if e["type"] in ("knob", "stepper"):
            dense = tab in ("OSC", "MOD")
            p.text(e["cx"], y + h + 3, short_label(e["key"])[:11] if dense else short_label(e["key"]),
                   8, DIM, bold=True, anchor="ma")
            if not dense and y + h + 27 <= 628:
                p.text(e["cx"], y + h + 15, disp_of(e["key"])[:14], 9, VAL, bold=True, anchor="ma")
        elif e["type"] in ("vslider", "hslider"):
            p.text(e["cx"], y + h + 3, short_label(e["key"]), 8, DIM, bold=True, anchor="ma")
    return img.resize((W1, H1), Image.LANCZOS)

TAB_ORDER = ["MAIN", "ORB", "LAYER", "OSC", "FILTER", "ENV", "MOD", "QUAD", "FX", "ARP", "STACK", "MIXER", "BROWSE"]
SUBS = {"LAYER": 4, "OSC": 2, "MOD": 2}
composites = {}
for tab in TAB_ORDER:
    for sub in range(SUBS.get(tab, 1)):
        im = draw_face(tab, sub)
        name = tab.lower() if sub == 0 else "%s-%s" % (tab.lower(), "abcd"[sub] if tab == "LAYER" else sub + 1)
        im.convert("RGB").save(os.path.join(OUT, "composites", "tetra-%s.png" % name))
        composites[(tab, sub)] = im
print("composites:", len(composites))

# background plates: composite with control bodies painted out
def plate_for(tab, sub):
    im = composites[(tab, sub)].copy().convert("RGBA"); dd = ImageDraw.Draw(im, "RGBA")
    for e in [c for c in CONTROLS if c["tab"] == tab and c["sub"] == sub]:
        x, y, w, h = e["bounds"]
        dd.rounded_rectangle([x - 2, y - 2, x + w + 2, y + h + 16], radius=4, fill=PANEL + (255,))
    return im.convert("RGB")
plate_files = {}
for (tab, sub) in composites:
    fn = "ch_bg_%s.png" % (tab.lower() if sub == 0 else "%s_%d" % (tab.lower(), sub))
    plate_for(tab, sub).save(os.path.join(SKIN, fn)); plate_files[(tab, sub)] = fn

# browser tile: true centre crop of the MAIN face
main_im = composites[("MAIN", 0)].convert("RGB")
tile = main_im.crop(((W1 - 270) // 2, (H1 - 110) // 2, (W1 + 270) // 2, (H1 + 110) // 2))
tile.save(os.path.join(SKIN, "browser_images", "soundsmode.png"))
print("tile saved 270x110 centre crop of MAIN")

# ---------------------------------------------------------------- Q-Links
pages = []
for tab in TAB_ORDER:
    for sub in range(SUBS.get(tab, 1)):
        cs = [e for e in CONTROLS if e["tab"] == tab and e["sub"] == sub]
        cs.sort(key=lambda e: (e["cy"], e["cx"]))
        assert len(cs) >= 16, "%s/%d has only %d controls" % (tab, sub, len(cs))
        pages.append((tab, sub, [e["param"] for e in cs[:16]]))
ql = {"version": 4, "info": {"version": 1, "type": "CompleteDescription"},
      "Screen Mode Q-Links": {"version": 4, "map": [
          {"Tab": TAB_ORDER.index(tab) + 1, "SubTab": sub + 1, "Bank Direction": "Column",
           "Q-Links": {"Q-Link %d" % (j + 1): pg[j] for j in range(16)}}
          for (tab, sub, pg) in pages]},
      "Program Mode Q-Links": {"Q-Link %d" % (j + 1): pages[0][2][j] for j in range(16)}}
for fn in ("Q-Links.json", "Q-Links - 8by1.json"):
    json.dump(ql, open(os.path.join(SKIN, fn), "w"), indent=4)
print("Q-Link pages:", len(pages))

# ---------------------------------------------------------------- TUI.json
def focus_comp(w, h):
    return {"version": 2, "componentData": {"version": 1, "name": "Focus", "type": "Focus",
            "data": {"version": 1, "backgroundColour": "00000000", "outlineColour": "00000000",
                     "backgroundInset": 2.0, "outlineThickness": 0.0}},
            "handle remapping": {"version": 1, "map": []},
            "bounds": {"version": 2, "acceptsHWFocus": "No", "showWhenDataModelInvalid": "Show",
                       "whenVisible": "WhenFocussed", "boundsType": "Absolute",
                       "bounds": "0 0 %d %d" % (w, h), "additionalInvalidatingHandles": []}}
def bnds(w, h, hw="No"):
    return {"version": 2, "acceptsHWFocus": hw, "showWhenDataModelInvalid": "Show",
            "whenVisible": "Always", "boundsType": "Absolute", "bounds": "0 0 %d %d" % (w, h),
            "additionalInvalidatingHandles": []}
QLINK_ACTION = [{"version": 2, "onAction": "Mouse Down", "handler": "Q-Link", "handleName": "Data",
                 "additionalData": "", "handle remapping": {"version": 1, "map": []}}]
def def_base(actions, comps):
    return {"version": 4, "actions": actions,
            "backgroundData": {"version": 1, "focussed": {"version": 1, "colour": "0", "image": ""},
                               "unfocussed": {"version": 1, "colour": "0", "image": ""}},
            "ignoreMousePresses": False, "disableCoarseDataWheel": False, "repeats": 1,
            "hideQLinkBounds": True, "componentsData": comps}
defs = {}
def ctrl_def(e):
    key = "chCtrl_%s" % e["strip"][:-4]
    if key in defs: return key
    w, h = int(e["w"]), int(e["h"])
    drag = "Horizontal" if e["type"] == "hslider" else "Vertical"
    comps = [focus_comp(w, h),
             {"version": 2, "componentData": {"version": 1, "name": "Knob", "type": "Knob",
              "data": {"version": 5, "knobType": "FilmStrip", "filmStrip": e["strip"],
                       "numFrames": e["frames"], "invert": False, "dragOrientation": drag,
                       "handleName": "Data"}},
              "handle remapping": {"version": 1, "map": []}, "bounds": bnds(w, h)}]
    defs[key] = def_base(list(QLINK_ACTION), comps); return key

tabs = []
for ti, tab in enumerate(TAB_ORDER):
    for sub in range(SUBS.get(tab, 1)):
        root = [{"version": 2, "componentData": {"version": 1, "name": "Background", "type": "Image",
                 "data": {"version": 2, "imageType": "Regular", "colour": "0", "image": plate_files[(tab, sub)]}},
                 "handle remapping": {"version": 1, "map": []},
                 "bounds": {"version": 2, "acceptsHWFocus": "No", "showWhenDataModelInvalid": "Show",
                            "whenVisible": "Always", "boundsType": "Absolute", "bounds": "0 0 1280 628",
                            "additionalInvalidatingHandles": []}}]
        for e in [c for c in CONTROLS if c["tab"] == tab and c["sub"] == sub]:
            x, y, w, h = e["bounds"]
            if e["type"] == "plate":
                root.append({"version": 2, "componentData": {"version": 1, "name": e["key"], "type": "Image",
                             "data": {"version": 2, "imageType": "Regular", "colour": "0", "image": e["strip"]}},
                             "handle remapping": {"version": 1, "map": [{"key": "Data", "value": "Parameter %d" % e["param"]}]},
                             "bounds": {"version": 2, "acceptsHWFocus": "Yes", "showWhenDataModelInvalid": "Show",
                                        "whenVisible": "Always", "boundsType": "Absolute",
                                        "bounds": "%d %d %d %d" % (x, y, w, h), "additionalInvalidatingHandles": []}})
                continue
            key = ctrl_def(e)
            root.append({"version": 2, "componentData": {"version": 1, "name": e["key"], "type": key,
                         "data": {"version": 1, "handleName": "Data"}},
                         "handle remapping": {"version": 1, "map": [{"key": "Data", "value": "Parameter %d" % e["param"]}]},
                         "bounds": {"version": 2, "acceptsHWFocus": "Yes", "showWhenDataModelInvalid": "Hide",
                                    "whenVisible": "Always", "boundsType": "Absolute",
                                    "bounds": "%d %d %d %d" % (x, y, w, h), "additionalInvalidatingHandles": []}})
        rk = "Tetra|%s|%d" % (tab, sub); defs[rk] = def_base([], root)
        tabs.append({"version": 3, "tabName": tab, "fnKeyIndex": ti, "fnKeySubIndex": sub,
                     "qlinkBoundsData": ["0 0 0 0"], "componentName": rk,
                     "initialSize": "0 0 1280 628", "scale": 1.0})
local = [{"key": k, "value": v} for k, v in defs.items()]
tui = {"pageData": {"version": 1, "componentDefinitions": {"version": 2, "importFiles": [],
       "localComponentDefinitions": local}, "info": {"version": 1, "type": "CompleteDescription"}, "tabs": tabs}}
json.dump(tui, open(os.path.join(SKIN, "TUI.json"), "w"), indent=4)

# ---------------------------------------------------------------- controls.json
out = [{"name": PI[e["key"]]["name"], "key": e["key"], "param": e["param"], "tab": e["tab"],
        "sub": e["sub"], "type": e["type"], "bounds": e["bounds"], "frames": e["frames"],
        "strip": e["strip"], "dup": e["dup"],
        "default_frac": round(float(e["frac"]), 4), "default_index": int(e["idx"])} for e in CONTROLS]
json.dump({"plugin": "TETRA", "canvas": [1280, 628], "default_patch": PATCH0,
           "qlink_pages": {"%s/%d" % (t, s + 1): pg for (t, s, pg) in pages}, "controls": out},
          open(os.path.join(OUT, "controls.json"), "w"), indent=2)
print("skin files:", len(os.listdir(SKIN)), "controls:", len(CONTROLS))
print("done")
