#!/usr/bin/env python3
"""Ominous — canonical parameter surface (single source of truth).

This is a faithful port of the Phase 0 spike enumeration in
~/workspace/omnisphere-study/spikes/tetra_surface.c (build_surface()).
Indices are FROZEN exactly as enumerated there: do not reorder, insert or
remove parameters without a new surface A/B (PHASE0.md §4).

Phase 0 Spike 3 design rules baked in:
  - units live in labels only; no unit-baked display strings;
  - no formatValue-style overrides anywhere (the wrapper's framework
    formatting is the only display path);
  - every stepped selection is int-stepped with integer or name displays;
  - no stepped range above 942 except the single Now Patch display
    parameter (1200 steps);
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


def add(name, kind, steps=0, offset=0, label="", names=None, defn=0.0):
    P.append(dict(name=name, kind=kind, steps=steps, offset=offset,
                  label=label, names=names, defn=defn))


def addf(n, lab="", defn=0.5):
    add(n, FLOAT, label=lab, defn=defn)


def addi(n, steps, off, defn=None):
    # defn: explicit default in real units. Without one an Int parameter
    # defaults to its offset (the range minimum) — correct for counters
    # and zone bounds, wrong for centred semitone controls (see the
    # Coarse Tune / Harmonia Interval defaults below).
    add(n, INT, steps=steps, offset=off, defn=defn)


def addn(n, steps, names, defn=0.0):
    add(n, NAME, steps=steps, names=names, defn=defn)


# ---- name lists (identical to tetra_surface.c) ----
oscModes = ["Wavetable", "Sample", "Granular", "Synth"]
waveshapes = ["Soft Clip", "Hard Clip", "Foldback", "Tube", "Rectify", "Bit Crush"]
glideCurves = ["Linear", "OB Curve", "Mini Curve", "ARP Curve", "Glissando"]
filterTypes = ["LP Gentle 6", "LP Crisp 12", "LP Warm 12", "LP Juicy 12",
               "LP Warm 24", "LP Smooth 24", "LP Edge 24", "LP Power 24",
               "LP Resonant", "HP Crisp 12", "HP Juicy 12", "HP Juicy 24",
               "HP Power 24", "BP 12", "BP 24", "Notch", "Formant", "Resonator"]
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
           "Lo Fi", "Gate", "Limiter", "Widener"]
categories = ["Pads Atmos", "Textures", "Arps Seq", "Synth Brass Str", "Acoustic Hybrid",
              "Cinematic", "Vintage Analog", "Keys EP", "Bass", "Leads", "Plucks Bells",
              "Drums Perc", "SFX Design", "User"]
patchTypes = ["Init", "Designed", "Mutant", "Stack", "Split", "Arp", "Texture", "User"]
loopModes = ["Off", "Loop", "Ping Pong"]
onOff = ["Off", "On"]

# generated big lists, filled exactly as the spike fills them
wa = ["Formant", "Analog", "Digital", "Vocal", "Metal", "Glass", "PWM", "Sync",
      "Waves", "Spectral", "Choir", "Grain", "Pulse", "Saw", "Square", "Tri"]
wtPtr = ["WT%03d %s" % (i + 1, wa[i % 16]) for i in range(220)]
sa = ["Strings", "Keys", "Winds", "Metals", "Glass", "Voice", "Found", "Synth",
      "Pluck", "Bow", "Breath", "Hit"]
srcPtr = ["SRC%03d %s" % (i + 1, sa[i % 12]) for i in range(140)]
srcModPtr = ["LFO 1", "LFO 2", "LFO 3", "LFO 4", "LFO 5", "LFO 6", "Mod Env 1", "Mod Env 2",
             "Mod Env 3", "Mod Env 4", "Amp Env", "Filt Env", "Velocity", "Key Track",
             "Mod Wheel", "Aftertouch", "Poly AT", "Orb X", "Orb Y", "Macro 1", "Macro 2",
             "Macro 3", "Macro 4", "Macro 5", "Macro 6", "Random", "Constant", "Arp Step",
             "Pitch Bend", "Breath", "Pedal", "Quad Fader", "Note Gate", "LFO 1 Inv",
             "LFO 2 Inv", "Env Follower", "Voice Num", "Alt Gate", "Clock 16", "Manual"]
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
pa = ["Midnight", "Velvet", "Golden", "Silent", "Electric", "Paper", "Iron", "Liquid",
      "Amber", "Frozen", "Gentle", "Broken", "Solar", "Lunar", "Velvet", "Crystal"]
pb = ["Glass", "Cathedral", "Meadow", "Circuit", "Harbour", "Mirror", "Garden", "Engine",
      "Choir", "Desert", "Orchard", "Machine", "River", "Temple", "Meadow", "Signal"]
pc = ["Pad", "Keys", "Bass", "Lead", "Texture", "Arp", "Strings", "Bell",
      "Pluck", "Drone", "Pulse", "Sweep", "Hit", "Voice", "Wave", "Mist"]
patchPtr = ["%s %s %s" % (pa[(i // 80) % 16], pb[(i // 5) % 16], pc[i % 16])
            for i in range(1200)]


def build_surface():
    for l in range(1, 5):
        # oscillator core (7)
        addn("L%d Osc Mode" % l, 4, oscModes)
        addn("L%d Wavetable" % l, 220, wtPtr)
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
        # harmonia (13)
        addn("L%d Harmonia On" % l, 2, onOff)
        for hh in range(1, 5):
            addi("L%d Harm %d Interval" % (l, hh), 49, -24, defn=0.0)  # ±24 st, centred: default 0 (unison)
            addf("L%d Harm %d Level" % (l, hh), "%")
            addf("L%d Harm %d Detune" % (l, hh), "ct")
        # glide (4)
        addf("L%d Glide Time" % l, "ms")
        addn("L%d Glide Curve" % l, 5, glideCurves)
        addi("L%d Bend Up" % l, 13, 0)
        addi("L%d Bend Down" % l, 13, 0)
        # filters (11)
        addn("L%d F1 Type" % l, 18, filterTypes)
        addf("L%d F1 Cutoff" % l, "Hz", defn=0.8)
        addf("L%d F1 Res" % l, "%", defn=0.15)
        addf("L%d F1 Env Amt" % l, "%")
        addf("L%d F1 Key Track" % l, "%")
        addn("L%d F2 Type" % l, 18, filterTypes)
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
    # LFOs (36)
    for f in range(1, 7):
        addn("LFO %d Shape" % f, 8, lfoShapes)
        addf("LFO %d Rate" % f, "Hz")
        addn("LFO %d Rate Sync" % f, 13, syncRates)
        addf("LFO %d Delay" % f, "ms")
        addf("LFO %d Fade" % f, "ms")
        addf("LFO %d Amount" % f, "%")
    # matrix (120)
    for s in range(1, 25):
        addn("Mod %02d Source" % s, 40, srcModPtr)
        addn("Mod %02d Target" % s, 150, tgtPtr)
        addf("Mod %02d Amount" % s, "%")
        addn("Mod %02d Invert" % s, 2, onOff)
        addf("Mod %02d Smooth" % s, "ms")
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
    addi("Arp Step Transpose", 25, -12)
    addn("Arp Step Tie", 2, onOff)
    # FX rack (36)
    for s in range(1, 7):
        addn("FX %d Type" % s, 24, fxTypes)
        addf("FX %d Mix" % s, "%")
        for k in range(1, 5):
            addf("FX %d Param %d" % (s, k))
    # master rack (16)
    for s in range(1, 5):
        addn("MST %d Type" % s, 24, fxTypes)
        addf("MST %d Mix" % s, "%")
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
        addi("Stack %d Key Hi" % s, 128, 0)
        addi("Stack %d Vel Lo" % s, 128, 0)
        addi("Stack %d Vel Hi" % s, 128, 0)
        addf("Stack %d Fade" % s)
    addi("Stack Slot Select", 4, 1)
    addi("Stack Patch Step", 3, -1)
    # live slot (1)
    addi("Live Slot", 8, 1)
    # display block (3)
    addn("Now Patch", 1200, patchPtr)
    addn("Now Category", 14, categories)
    addn("Now Type", 8, patchTypes)
    # master (3)
    addf("Master Volume", "%")
    addf("Master Cutoff", "Hz", defn=1.0)
    addf("Master Res", "%", defn=0.0)
    # ---- APPEND-ONLY Dec 10, 2026: Omnisphere 2 velocity + filter zoom
    # (indices 566..=599; 0..=565 untouched). Wallace: "1:1 velocity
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
        addn("L%d Filter Power" % l, 2, onOff, defn=1.0)
        addn("L%d F1 Power" % l, 2, onOff, defn=1.0)
        addn("L%d F2 Power" % l, 2, onOff, defn=1.0)
        addn("L%d Key Invert" % l, 2, onOff)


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
    if name.startswith("Orb "):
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
    assert len(P) == 600, "surface must be 600 params (566 frozen + 34 appended), got %d" % len(P)
    keys = [key_of(p["name"]) for p in P]
    assert len(set(keys)) == len(keys), "key collision"
    for p, k in zip(P, keys):
        p["key"] = k
        p["owner"] = owner(p["name"])
        if p["kind"] in (INT, NAME):
            assert p["name"] != "Now Patch" or p["steps"] == 1200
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
        params.append(d)
    with open(os.path.join(ROOT, "vst", "params.json"), "w") as f:
        json.dump({"name": "Ominous", "params": params}, f, indent=1)
        f.write("\n")

    # ---- vst/presets.json: 1200 programs, one per library slot ----
    now_patch_idx = keys.index("now_patch")
    presets = [{"name": patchPtr[i], "values": {"now_patch": i}} for i in range(1200)]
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
    out.append("// GENERATED by design/gen_params.py from the frozen Phase 0")
    out.append("// spike enumeration (tetra_surface.c). Do not edit by hand;")
    out.append("// indices are frozen — see design/gen_params.py and PHASE0.md §4.")
    out.append("#![allow(clippy::all)]")
    out.append("")
    out.append("pub const NP: usize = %d;" % len(P))
    out.append("pub const NUM_PROGRAMS: usize = 1200;")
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
