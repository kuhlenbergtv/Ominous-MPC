#!/usr/bin/env python3
"""Ominous MPC — canonical parameter surface (single source of truth).

This is a faithful port of the Phase 0 spike enumeration in
~/workspace/omnisphere-study/spikes/tetra_surface.c (build_surface()).
PACKAGE A (Wallace, Dec 10, 2026: "Do package A, 467 parameters"):
nothing had shipped, so indices were re-laid cleanly once — 600
- mod-matrix editor 114 (120 -> 6; all 24 slots are patch state)
- LFO editor 29 (36 -> 7; all 6 LFOs are patch state)
- free 8 (Harmonia On x4, Filter Power x4) = 449, + 18 lean
integration (View 1, Browser Directory 1, triggers 4, browser rows
12) = 467 exactly. See PACKAGE-A.md. Indices are FROZEN from here:
do not reorder, insert or remove parameters without a new surface
A/B (PHASE0.md §4). Parameters are not patch data: the matrix slots
and LFO configurations live in the patch state (QDRA1 matrix/lfo
sections) and are edited one at a time through the editor params,
the same pattern the arp steps and stack patches already used.

Phase 0 Spike 3 design rules baked in:
  - units live in labels only; no unit-baked display strings;
  - no formatValue-style overrides anywhere (the wrapper's framework
    formatting is the only display path);
  - every stepped selection is int-stepped with integer or name displays;
  - no stepped range above 942 except the single Now Patch display
    parameter (1200 steps; int + dynamic_display + nudge_pct 10 since
    Dec 10, 2026, so a data-wheel click steps exactly one preset —
    same index/range/default/state value as the earlier option form);
  - stack-slot patch indices are patch STATE, not parameters (edited via
    the 2-parameter slot editor: Stack Slot Select + Stack Patch Step).

Generates:
  vst/params.json          wrapper format, VST index order
  vst/presets.json         1200 wrapper programs (one per library slot)
  engine/src/params_gen.rs indices, defaults, ranges, name lists, owners
  design/params_index.json key -> {index, kind, ...} doc for face/library
"""
import json
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

FLOAT, INT, NAME = "float", "int", "name"
P = []  # (name, kind, steps, offset, unit_label, names, default_normalised)


def add(name, kind, steps=0, offset=0, label="", names=None, defn=0.0, flags=None):
    P.append(dict(name=name, kind=kind, steps=steps, offset=offset,
                  label=label, names=names, defn=defn, flags=flags or {}))


def addf(n, lab="", defn=0.5, flags=None):
    add(n, FLOAT, label=lab, defn=defn, flags=flags)


def addi(n, steps, off, defn=None, names=None, flags=None):
    # defn: explicit default in real units. Without one an Int parameter
    # defaults to its offset (the range minimum) — correct for counters
    # and zone bounds, wrong for centred semitone controls (see the
    # Coarse Tune / Harmonia Interval defaults below).
    # names on an Int are ENGINE-side only (Now Patch): they stay in
    # params_gen.rs for program_name/dynamic_display, but the wrapper
    # surface is a plain int, never an option list.
    add(n, INT, steps=steps, offset=off, names=names, defn=defn, flags=flags)


def addn(n, steps, names, defn=0.0, flags=None):
    add(n, NAME, steps=steps, names=names, defn=defn, flags=flags)


# ---- name lists (identical to tetra_surface.c) ----
oscModes = ["Wavetable", "Sample", "Granular", "Synth"]
waveshapes = ["Soft Clip", "Hard Clip", "Foldback", "Tube", "Rectify", "Bit Crush"]
glideCurves = ["Linear", "OB Curve", "Mini Curve", "ARP Curve", "Glissando", "Auto Bend Up", "Auto Bend Down"]
filterTypes = ["LP Gentle 6", "LP Crisp 12", "LP Warm 12", "LP Juicy 12",
               "LP Warm 24", "LP Smooth 24", "LP Edge 24", "LP Power 24",
               "LP Resonant", "HP Crisp 12", "HP Juicy 12", "HP Juicy 24",
               "HP Power 24", "BP 12", "BP 24", "Notch", "Formant", "Resonator",
               "Classic LP 12", "Classic LP 24", "Jupiter LP 12", "Jupiter LP 24",
               "Beefy LP 12", "Beefy LP 24", "OB LP 12", "OB HP 12",
               "French LP 12", "French LP 24", "Subtle LP 12", "Subtle HP 12",
               "Sauce LP 12", "Sauce LP 24", "Sauce BP 12", "Beefy HP 24",
               "Jupiter BP 12", "French Notch"]
vcurves = ["Linear", "Exp Positive", "Exp Negative", "Flat", "Custom"]
masterModes = ["LPF", "HPF"]
routings = ["Series", "Parallel", "Single"]
lfoShapes = ["Sine", "Triangle", "Square", "Saw Up", "Saw Down", "Ramp", "S and H", "Noise"]
syncRates = ["Free", "1/1", "1/2", "1/2 T", "1/4", "1/4 T", "1/8", "1/8 T", "1/16", "1/16 T",
             "1/32", "3/16", "3/8"]
arpModes = ["Up", "Down", "Up Down", "Random", "As Played", "Chord", "Strum", "Echo"]
fxTypes = ["Chorus", "Flanger", "Phaser", "Delay", "Ping Pong", "Reverb Hall", "Reverb Plate",
           "Shimmer", "Compressor", "EQ Three", "Distortion", "Amp Sim", "Rotary", "Tremolo",
           "Vibrato", "Ring Mod", "Freq Shift", "Resonator", "Inner Morph", "Backward",
           "Lo Fi", "Gate", "Limiter", "Widener", "Dual Freq Shift", "Shimmer Verb",
           "Backward Verb", "Pump", "Tape Delay", "Granular Cloud", "Vocoder",
           "Auto Pan", "Saturator", "Comb", "Ensemble", "Dimension"]
categories = ["All", "Atmospheric Keys", "Plucks", "Bells", "Guitars", "Dark Pads",
              "Bass", "Leads", "Strings & Choir", "Arps & Sequences",
              "Cinematic Textures", "User"]  # trap rebuild Dec 11 2026: no Drums/SFX
patchTypes = ["All", "Init", "Designed", "Mutant", "Stack", "Split", "Arp", "Texture", "User"]
loopModes = ["Off", "Loop", "Ping Pong"]
# the approved Omnisphere 2 page set (Dec 10, 2026); View is the real
# page state the face binds to (engine stores it, state round-trips it)
views = ["Main", "Main Globals", "Browse", "Layer A", "Layer B", "Layer C",
         "Layer D", "Zoom", "Mod", "Orb", "Quad", "Arp", "Stack Live",
         "FX", "Mixer"]
onOff = ["Off", "On"]
quadSources = ["Off", "Mod Wheel", "Aftertouch", "Orb X", "Orb Y", "Breath", "Pedal"]

# generated big lists, filled exactly as the spike fills them
wa = ["Formant", "Analog", "Digital", "Vocal", "Metal", "Glass", "PWM", "Sync",
      "Waves", "Spectral", "Choir", "Grain", "Pulse", "Saw", "Square", "Tri"]
wtPtr = ["WT%03d %s" % (i + 1, wa[i % 16]) for i in range(638)]
sa = ["Strings", "Keys", "Winds", "Metals", "Glass", "Voice", "Found", "Synth",
      "Pluck", "Bow", "Breath", "Hit"]
srcPtr = ["SRC%03d %s" % (i + 1, sa[i % 12]) for i in range(140)]
srcModPtr = ["LFO 1", "LFO 2", "LFO 3", "LFO 4", "LFO 5", "LFO 6", "Mod Env 1", "Mod Env 2",
             "Mod Env 3", "Mod Env 4", "Amp Env", "Filt Env", "Velocity", "Key Track",
             "Mod Wheel", "Aftertouch", "Poly AT", "Orb X", "Orb Y", "Macro 1", "Macro 2",
             "Macro 3", "Macro 4", "Macro 5", "Macro 6", "Random", "Constant", "Arp Step",
             "Pitch Bend", "Breath", "Pedal", "Quad Fader", "Note Gate", "LFO 1 Inv",
             "LFO 2 Inv", "Env Follower", "Voice Num", "Alt Gate", "Clock 16", "Manual",
             "LFO 7", "LFO 8", "LFO 7 Inv", "LFO 8 Inv", "Alternating", "Three Step", "Bias"]
tb = ["Cutoff 1", "Cutoff 2", "Res 1", "Res 2", "WT Pos", "Pitch", "Level", "Pan",
      "FM Amt", "Grain Dens", "Grain Size", "Harm Level", "Env Amt", "Saturation",
      "Freq Shift", "Detune", "Send Verb", "Send Dly", "Amp", "Timbre"]
tgtPtr = []
t = 0
for l in range(4):
    for j in range(20):
        if t >= 150:
            break
        tgtPtr.append("L%d %s" % (l + 1, tb[j]))
        t += 1
fxT = ["FX1 Mix", "FX2 Mix", "FX3 Mix", "FX4 Mix", "FX5 Mix", "FX6 Mix",
       "Orb Depth", "Arp Swing", "Master Cut", "Master Res"]
for j in range(10):
    if t >= 150:
        break
    tgtPtr.append(fxT[j])
    t += 1
while t < 150:
    tgtPtr.append("Macro %d Amt" % (t - 139))  # spike quirk, kept verbatim
    t += 1
# Authored library (Dec 10, 2026): names/categories/briefs are the
# checked metadata, never regenerated placeholder combinations.
with open(os.path.join(ROOT, "design", "library-metadata.json")) as _f:
    _library = json.load(_f)
assert len(_library["presets"]) == 1100
patchPtr = [p["name"] for p in _library["presets"]]
assert len(set(patchPtr)) == 1100


def build_surface():
    for l in range(1, 5):
        # oscillator core (7)
        addn("L%d Osc Mode" % l, 4, oscModes)
        addn("L%d Wavetable" % l, 638, wtPtr)
        addf("L%d WT Position" % l)
        addn("L%d Soundsource" % l, 140, srcPtr)
        addi("L%d Coarse Tune" % l, 49, -24, defn=0.0)  # ±24 st, centred: default 0 (concert pitch)
        addf("L%d Fine Tune" % l, "ct")
        addf("L%d Osc Level" % l, "%")
        # granular (6)
        addn("L%d Granular On" % l, 2, onOff)
        addf("L%d Grain Density" % l)
        addf("L%d Grain Size" % l, "ms")
        addf("L%d Grain Position" % l, "%")
        addf("L%d Grain Spread" % l, "%")
        addf("L%d Grain Pitch Jit" % l, "%")
        # synth processors (7)
        addf("L%d FM Amount" % l, "%")
        addf("L%d FM Ratio" % l)
        addf("L%d Ring Amount" % l, "%")
        addf("L%d Waveshape Amt" % l, "%")
        addn("L%d Waveshape Type" % l, 6, waveshapes)
        addf("L%d Timbre Shift" % l)
        addf("L%d Freq Shift" % l, "Hz")
        # unison (4)
        addi("L%d Unison Voices" % l, 8, 1)
        addf("L%d Unison Detune" % l, "ct")
        addf("L%d Unison Mix" % l, "%")
        addf("L%d Phase Scatter" % l, "%")
        # harmonia (12; Package A dropped Harmonia On — levels at zero
        # ARE off, so the levels now default to 0 and the Init patch is
        # unchanged by the removal)
        for hh in range(1, 5):
            addi("L%d Harm %d Interval" % (l, hh), 49, -24, defn=0.0)  # ±24 st, centred: default 0 (unison)
            addf("L%d Harm %d Level" % (l, hh), "%", defn=0.0)
            addf("L%d Harm %d Detune" % (l, hh), "ct")
        # glide (4)
        addf("L%d Glide Time" % l, "ms")
        addn("L%d Glide Curve" % l, 7, glideCurves)
        addi("L%d Bend Up" % l, 13, 0, defn=2.0)    # musical default: a whole tone
        addi("L%d Bend Down" % l, 13, 0, defn=2.0)  # (was 0: bend wired but range-less)
        # filters (11)
        addn("L%d F1 Type" % l, 36, filterTypes)
        addf("L%d F1 Cutoff" % l, "Hz", defn=0.8)
        addf("L%d F1 Res" % l, "%", defn=0.15)
        addf("L%d F1 Env Amt" % l, "%")
        addf("L%d F1 Key Track" % l, "%")
        addn("L%d F2 Type" % l, 36, filterTypes)
        addf("L%d F2 Cutoff" % l, "Hz", defn=0.8)
        addf("L%d F2 Res" % l, "%", defn=0.15)
        addn("L%d Filter Routing" % l, 3, routings)
        addf("L%d Filter Mix" % l, "%")
        addf("L%d Filter Saturate" % l, "%", defn=0.0)
        # amp env (5)
        addf("L%d Amp Attack" % l, "ms")
        addf("L%d Amp Decay" % l, "ms")
        addf("L%d Amp Sustain" % l, "%")
        addf("L%d Amp Release" % l, "ms")
        addf("L%d Amp Vel Amt" % l, "%")
        # filter env (4)
        addf("L%d FEnv Attack" % l, "ms")
        addf("L%d FEnv Decay" % l, "ms")
        addf("L%d FEnv Sustain" % l, "%")
        addf("L%d FEnv Release" % l, "ms")
        # strip (6)
        addf("L%d Level" % l, "%")
        addf("L%d Pan" % l)
        addn("L%d Mute" % l, 2, onOff)
        addn("L%d Solo" % l, 2, onOff)
        addf("L%d Send Verb" % l, "%")
        addf("L%d Send Delay" % l, "%")
    # shared: mod envs (28)
    for e in range(1, 5):
        addf("ModEnv %d Attack" % e, "ms")
        addf("ModEnv %d Decay" % e, "ms")
        addf("ModEnv %d Sustain" % e, "%")
        addf("ModEnv %d Release" % e, "ms")
        addn("ModEnv %d Loop" % e, 3, loopModes)
        addf("ModEnv %d Chaos" % e, "%")
        addf("ModEnv %d Amount" % e, "%")
    # LFO editor (7; Package A: all 6 LFO configurations are patch
    # state, edited one at a time — 36 -> 7, no LFO lost)
    addi("LFO Select", 8, 1)
    addn("LFO Shape", 8, lfoShapes)
    addf("LFO Rate", "Hz")
    addn("LFO Rate Sync", 13, syncRates)
    addf("LFO Delay", "ms")
    addf("LFO Fade", "ms")
    addf("LFO Amount", "%")
    # mod matrix editor (6; Package A: all 24 slots are patch state,
    # edited one at a time — 120 -> 6, no slot lost)
    addi("Mod Select", 48, 1)
    addn("Mod Source", len(srcModPtr), srcModPtr)
    addn("Mod Target", 150, tgtPtr)
    addf("Mod Amount", "%")
    addn("Mod Invert", 2, onOff)
    addf("Mod Smooth", "ms")
    # orb (6)
    addf("Orb X")
    addf("Orb Y")
    addf("Orb Depth", "%")
    addf("Orb Inertia", "%")
    addn("Orb Attractor", 2, onOff)
    addf("Orb Attractor Rate")
    # macros (6)
    for m in ["Tone", "Ambience", "Filter", "Envelope", "Vibrato", "Unison"]:
        addf("Macro %s" % m, "%")
    # arp (11)
    addn("Arp On", 2, onOff)
    addn("Arp Mode", 8, arpModes)
    addn("Arp Rate", 13, syncRates)
    addi("Arp Octaves", 4, 1)
    addf("Arp Swing", "%")
    addf("Arp Gate", "%")
    addi("Arp Step Select", 32, 1)
    addf("Arp Step Vel", "%")
    addf("Arp Step Len", "%")
    addi("Arp Step Transpose", 25, -12, defn=0.0)  # centred: 0, not the -12 minimum
    addn("Arp Step Tie", 2, onOff)
    # FX rack (36)
    for s in range(1, 7):
        addn("FX %d Type" % s, 36, fxTypes)
        addf("FX %d Mix" % s, "%", defn=0.0)  # Init gain (Dec 10): 10 choruses at 0.5 clipped 32 notes; library zeroes mixes anyway
        for k in range(1, 5):
            addf("FX %d Param %d" % (s, k))
    # master rack (16)
    for s in range(1, 5):
        addn("MST %d Type" % s, 36, fxTypes)
        addf("MST %d Mix" % s, "%", defn=0.0)
        addf("MST %d Param 1" % s)
        addf("MST %d Param 2" % s)
    # send masters (2)
    addf("Send Verb Level", "%")
    addf("Send Delay Level", "%")
    # stack (30): slot strips + 2-param patch editor (patch index is state)
    for s in range(1, 5):
        addf("Stack %d Level" % s, "%")
        addf("Stack %d Pan" % s)
        addi("Stack %d Key Lo" % s, 128, 0)
        addi("Stack %d Key Hi" % s, 128, 0, defn=127.0)  # full range, not 0-0
        addi("Stack %d Vel Lo" % s, 128, 0)
        addi("Stack %d Vel Hi" % s, 128, 0, defn=127.0)
        addf("Stack %d Fade" % s)
    addi("Stack Slot Select", 4, 1)
    addi("Stack Patch Step", 3, -1)
    # live slot (1)
    addi("Live Slot", 8, 1)
    # display block (3)
    # Now Patch is an INT, not a 1200-option list (Dec 10, 2026 data-wheel
    # shim): the wrapper settles options before the engine sees them, so
    # a wheel click (1/100 of range) crossed ~12 presets and a Q-Link
    # event (1/128) ~9. "nudge_pct": 10 applies only to display:"int"
    # params — any off-step move up to 10% of the range is ONE step, so
    # wheel and Q-Link step exactly one preset; exact-step sets,
    # presets.json programs (direct eng_set) and QDRA1 chunks still land
    # outright. The name text comes from the engine ("now_patch_display",
    # already answered) via "dynamic_display"; patchPtr rides along
    # engine-side only (see addi), so names/browser rows are unchanged.
    # Index (413), range (0..1199), default and state value are identical
    # to the option form — no index moved, QDRA1 unchanged.
    addi("Now Patch", 1100, 0, defn=0.0, names=patchPtr,
         flags={"dynamic_display": True, "nudge_pct": 10})
    addn("Now Category", len(categories), categories)
    addn("Now Type", len(patchTypes), patchTypes)
    # master (3)
    addf("Master Volume", "%")
    addf("Master Cutoff", "Hz", defn=1.0)
    addf("Master Res", "%", defn=0.0)
    # ---- Omnisphere 2 velocity + filter zoom (Dec 10, 2026; originally
    # appended 566..=599, re-laid by Package A). Wallace: "1:1 velocity
    # curves and low pass high pass". Spec: ominous-velocity-filter-spec.
    addn("VCurve Preset", 5, vcurves)
    addf("VCurve Point X")
    addf("VCurve Point Y")
    addf("VCurve Slope")    # 0..1 -> slope 0..2 (0.5 = 1)
    addf("VCurve Offset")   # 0..1 -> -0.5..+0.5 (0.5 = 0)
    addn("Master Filter Mode", 2, masterModes)
    for l in range(1, 5):
        addf("L%d Filt Vel Amt" % l, "%")
        addf("L%d Filter Spread" % l)  # centre = none, ends = +-1 octave L/R
        addf("L%d Filter Gain" % l, "%")  # 0 = mute, 0.5 = unity, 1 = +9.54 dB
        # Package A dropped the overall Filter Power: F1/F2 Power remain
        # (both off = gain only, the same sound the master switch made)
        addn("L%d F1 Power" % l, 2, onOff, defn=1.0)
        addn("L%d F2 Power" % l, 2, onOff, defn=1.0)
        addn("L%d Key Invert" % l, 2, onOff)
    # ---- Package A lean integration (+18 -> 467 exactly)
    addn("View", len(views), views)
    # the browser directory: which page of 12 the browser rows show
    # (1200 patches / 12 rows = 100 directories, 1-based). Setting it
    # re-windows the rows without loading; loading a patch moves it to
    # that patch's directory. Category filtering rides the library
    # metadata when it lands; no category is invented here.
    addi("Browser Directory", 92, 1)  # ceil(1100/12)
    # momentary triggers: act only on ON, self-reset in the engine (and
    # the wrapper springs momentary params back); OFF is a no-op.
    addn("Mutate", 2, onOff, flags={"momentary": True})
    addn("Clear", 2, onOff, flags={"momentary": True})       # Orb clear: cursor to centre
    addn("Prev Patch", 2, onOff, flags={"momentary": True})
    addn("Next Patch", 2, onOff, flags={"momentary": True})
    # browser rows: 12 string-display slots driven by the patch list
    # itself (get_param returns the row's patch name, "<key>_on" the
    # selection highlight; tapping a row ON loads that patch). String
    # display, NOT 12 more 1200-option lists: the stepped surface keeps
    # Now Patch as its single 1200-step exceedance.
    for r in range(1, 13):
        addf("Browser Row %d" % r, defn=0.0, flags={"display": "string"})

    # ---- Omnisphere 3 482 package (+15 exactly; Wallace Dec 10, 2026)
    # Quadzone editor (9): zones/fader ranges are stored patch state.
    addi("Quad Select", 4, 1)
    addi("Quad Key Lo", 128, 0)
    addi("Quad Key Hi", 128, 0, defn=127.0)
    addi("Quad Vel Lo", 128, 0)
    addi("Quad Vel Hi", 128, 0, defn=127.0)
    addf("Quad Fade", defn=0.0)
    addf("Quad Fader Lo", defn=0.0)
    addf("Quad Fader Hi", defn=1.0)
    addn("Quad Fader Source", len(quadSources), quadSources)
    for l in range(1, 5):
        addf("L%d Drift" % l, "%", defn=0.0)
    addf("Mutation Depth", "%")
    addf("Mod Smooth Fall", "ms")
    # Transpose appended Dec 11 2026 (Wallace default for instruments):
    # index 482, nothing before it moved, old QDRA2 bodies restore short.
    addi("Transpose", 25, -12, defn=0.0)


# ---- module ownership (interface freeze; see design/INTERFACES.md) ----
def owner(name):
    if re.match(r"L\d (F1|F2|Filter |Filt |Key )", name) or name.startswith("VCurve ") or name in ("Master Cutoff", "Master Res", "Master Filter Mode"):
        return "filters"
    if re.match(r"L\d (Amp |FEnv )", name) or name.startswith(("ModEnv ", "LFO ", "Mod ")):
        return "modulation"
    if re.match(r"L\d (Level|Pan|Mute|Solo|Send )", name) or name.startswith(("Stack ", "Live Slot")):
        return "stack"
    if name.startswith("L"):
        return "oscillators"
    if name.startswith(("Orb ", "Quad ")) :
        return "orbzone"
    if name.startswith("Macro "):
        return "macros"
    if name.startswith("Arp "):
        return "arp"
    if name.startswith(("FX ", "MST ", "Send ")):
        return "fx"
    return "core"  # Now Patch / Now Category / Now Type / Master Volume


def key_of(name):
    return re.sub(r"_+", "_", re.sub(r"[^a-z0-9]+", "_", name.lower())).strip("_")


def real_default(p):
    if p["kind"] == FLOAT:
        return float(p["defn"])
    if p["kind"] == INT:
        if p["defn"] is not None:
            return float(p["defn"])
        return float(p["offset"])
    return float(p["defn"] or 0.0)


def main():
    build_surface()
    assert len(P) == 483, "483 params (482 + appended Transpose), got %d" % len(P)
    keys = [key_of(p["name"]) for p in P]
    assert len(set(keys)) == len(keys), "key collision"
    for p, k in zip(P, keys):
        p["key"] = k
        p["owner"] = owner(p["name"])
        if p["kind"] in (INT, NAME):
            assert p["name"] != "Now Patch" or p["steps"] == 1100
            assert p["steps"] <= 942 or p["name"] == "Now Patch", p["name"]

    # ---- vst/params.json ----
    params = []
    for p in P:
        if p["kind"] == FLOAT:
            d = {"key": p["key"], "name": p["name"], "min": 0, "max": 1, "default": real_default(p)}
            if p["label"]:
                d["unit"] = p["label"]
        elif p["kind"] == INT:
            d = {"key": p["key"], "name": p["name"], "min": p["offset"],
                 "max": p["offset"] + p["steps"] - 1, "default": int(real_default(p)),
                 "display": "int"}
        else:
            d = {"key": p["key"], "name": p["name"], "options": p["names"], "default": int(real_default(p))}
        d.update(p["flags"])
        params.append(d)
    with open(os.path.join(ROOT, "vst", "params.json"), "w") as f:
        json.dump({"name": "Ominous MPC", "params": params}, f, indent=1)
        f.write("\n")

    with open(os.path.join(ROOT, "vst", "params.lock"), "w") as f:
        f.write("\n".join(keys) + "\n")

    # ---- vst/presets.json: 1200 programs, one per library slot ----
    now_patch_idx = keys.index("now_patch")
    presets = [{"name": patchPtr[i], "values": {"now_patch": i}} for i in range(1100)]
    with open(os.path.join(ROOT, "vst", "presets.json"), "w") as f:
        json.dump({"presets": presets}, f, indent=1)
        f.write("\n")

    # ---- design/params_index.json ----
    doc = {}
    for i, p in enumerate(P):
        doc[p["key"]] = {"index": i, "name": p["name"], "kind": p["kind"],
                         "steps": p["steps"] or None, "offset": p["offset"] or None,
                         "unit": p["label"] or None,
                         "names": len(p["names"]) if p["names"] else None,
                         "default": real_default(p), "owner": p["owner"]}
    with open(os.path.join(ROOT, "design", "params_index.json"), "w") as f:
        json.dump(doc, f, indent=1)
        f.write("\n")

    # ---- engine/src/params_gen.rs ----
    lists = {}
    for p in P:
        if p["names"] is not None:
            lists.setdefault(tuple(p["names"]), None)
    for i, k in enumerate(lists):
        lists[k] = "NAMES_%d" % i

    def rs_str(s):
        return '"%s"' % s.replace("\\", "\\\\").replace('"', '\\"')

    out = []
    out.append("// GENERATED by design/gen_params.py (482 package, 482 params,")
    out.append("// Dec 10 2026). Do not edit by hand; indices are frozen from")
    out.append("// here — see design/gen_params.py, PACKAGE-A.md and PHASE0.md §4.")
    out.append("#![allow(clippy::all)]")
    out.append("")
    out.append("pub const NP: usize = %d;" % len(P))
    out.append("pub const NUM_PROGRAMS: usize = 1100;")
    out.append("")
    out.append("#[derive(Copy, Clone, PartialEq, Eq, Debug)]")
    out.append("pub enum Kind { Float, Int, Name }")
    out.append("")
    out.append("#[derive(Copy, Clone, PartialEq, Eq, Debug)]")
    out.append("pub enum Owner { Core, Oscillators, Filters, Modulation, OrbZone, Macros, Arp, Stack, Fx }")
    out.append("")
    out.append("pub struct ParamDef {")
    out.append("    pub key: &'static str,")
    out.append("    pub name: &'static str,")
    out.append("    pub kind: Kind,")
    out.append("    /// stepped count for Int/Name kinds (0 for Float)")
    out.append("    pub steps: i32,")
    out.append("    /// value offset for Int kind (min real value)")
    out.append("    pub offset: i32,")
    out.append("    /// unit label — units live in labels ONLY, never in displays")
    out.append("    pub unit: &'static str,")
    out.append("    pub names: &'static [&'static str],")
    out.append("    /// default in real units (Float: 0..1, Int: offset..offset+steps-1, Name: index)")
    out.append("    pub def: f32,")
    out.append("    pub owner: Owner,")
    out.append("}")
    out.append("")
    for names, ident in lists.items():
        out.append("pub static %s: &[&str] = &[%s];" % (ident, ", ".join(rs_str(n) for n in names)))
    out.append("")
    kind_rs = {FLOAT: "Kind::Float", INT: "Kind::Int", NAME: "Kind::Name"}
    owner_rs = {"core": "Owner::Core", "oscillators": "Owner::Oscillators",
                "filters": "Owner::Filters", "modulation": "Owner::Modulation",
                "orbzone": "Owner::OrbZone", "macros": "Owner::Macros",
                "arp": "Owner::Arp", "stack": "Owner::Stack", "fx": "Owner::Fx"}
    out.append("pub static PARAMS: [ParamDef; NP] = [")
    for p in P:
        names_ref = lists[tuple(p["names"])] if p["names"] is not None else "&[]"
        out.append("    ParamDef { key: %s, name: %s, kind: %s, steps: %d, offset: %d, "
                   "unit: %s, names: %s, def: %s, owner: %s }," % (
                       rs_str(p["key"]), rs_str(p["name"]), kind_rs[p["kind"]],
                       p["steps"], p["offset"], rs_str(p["label"]), names_ref,
                       repr(real_default(p)) + "f32" if False else ("%gf32" % real_default(p)),
                       owner_rs[p["owner"]]))
    out.append("];")
    out.append("")
    def rs_float(v):
        s = "%g" % v
        return s if ("." in s or "e" in s) else s + ".0"

    out.append("pub static DEFAULTS: [f32; NP] = [")
    out.append("    " + ", ".join(rs_float(real_default(p)) for p in P))
    out.append("];")
    out.append("")
    out.append("/// Real-value (min, max) per parameter, for clamping set_param.")
    out.append("pub static RANGES: [(f32, f32); NP] = [")
    rows = []
    for p in P:
        if p["kind"] == FLOAT:
            rows.append("(0.0, 1.0)")
        elif p["kind"] == INT:
            rows.append("(%d.0, %d.0)" % (p["offset"], p["offset"] + p["steps"] - 1))
        else:
            rows.append("(0.0, %d.0)" % (p["steps"] - 1))
    out.append("    " + ", ".join(rows))
    out.append("];")
    out.append("")
    for i, p in enumerate(P):
        out.append("pub const P_%s: usize = %d;" % (p["key"].upper(), i))
    out.append("")
    out.append("pub fn key_index(key: &str) -> Option<usize> {")
    out.append("    match key {")
    for i, p in enumerate(P):
        out.append("        %s => Some(%d)," % (rs_str(p["key"]), i))
    out.append("        _ => None,")
    out.append("    }")
    out.append("}")
    out.append("")
    with open(os.path.join(ROOT, "engine", "src", "params_gen.rs"), "w") as f:
        f.write("\n".join(out))

    print("params: %d (now_patch index %d)" % (len(P), now_patch_idx))
    from collections import Counter
    print("owners:", dict(Counter(p["owner"] for p in P)))


if __name__ == "__main__":
    main()
