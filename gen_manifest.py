"""Writes package/print-threads/plugin.json (UTF-8, no BOM)."""
import json, pathlib

VERSION = "1.1.0"

SIZES = [("M3", 0.5), ("M4", 0.7), ("M5", 0.8), ("M6", 1.0), ("M8", 1.25), ("M10", 1.5),
         ("M12", 1.75), ("M16", 2.0), ("M20", 2.5), ("M24", 3.0)]

def size_field(first):
    opts = [first] + [{"const": s, "title": f"{s} (ISO pitch {p:g})"} for s, p in SIZES] + \
           [{"const": "custom", "title": "Custom (enter diameter)"}]
    return opts

def pitch_field(default):
    return {
        "type": "number", "title": "Pitch", "unit": "mm", "default": default,
        "minimum": 0, "maximum": 50,
        "description": "0 = automatic: ISO coarse pitch at 60°, 1.5× that at 90° (e.g. M10 → 2.25 mm), "
                       "so enough flank is left after the clearance. Both mating parts need the same pitch.",
    }

FLANK = {
    "type": "string", "title": "Flank angle", "default": "90",
    "description": "90° has gentle 45° overhangs and prints cleanly without supports, but only mates with 90° "
                   "counterparts (both printed). Choose 60° (ISO) for metal screws and nuts.",
    "oneOf": [
        {"const": "90", "title": "90° – print-optimised (recommended)"},
        {"const": "60", "title": "60° – metric (ISO)"},
        {"const": "custom", "title": "Custom"},
    ],
}
FLANK_ANGLE = {
    "type": "number", "title": "Angle", "unit": "°", "default": 90, "minimum": 20, "maximum": 90,
    "description": "Included angle of the V profile (20–90°).",
    "x-solidcraft-visible-when": {"field": "flank", "eq": "custom"},
}
DIAMETER = {
    "type": "number", "title": "Nominal diameter", "unit": "mm", "default": 10, "minimum": 1, "maximum": 300,
    "description": "Major diameter of the thread without clearance.",
    "x-solidcraft-visible-when": {"field": "size", "eq": "custom"},
}

thread = {
    "name": "thread",
    "effect": "edit",
    "slots": [{"kind": "ribbon", "name": "Model", "label": "Print thread on face"}],
    "input_schema": {
        "title": "Print thread on face",
        "type": "object",
        "x-solidcraft-field-order": "declared",
        "x-solidcraft-sections": "collapsible",
        "required": ["face"],
        "properties": {
            "face": {
                "type": "array", "title": "Cylindrical face", "minItems": 1, "maxItems": 1,
                "description": "Shaft surface (external thread/bolt) or hole wall (internal thread/nut). "
                               "Click near the end where the thread should start.",
                "x-solidcraft-selection": {"version": 1, "accept": ["face"]},
            },
            "kind": {
                "type": "string", "title": "Thread type", "default": "auto",
                "oneOf": [
                    {"const": "auto", "title": "Detect automatically"},
                    {"const": "external", "title": "External (bolt)"},
                    {"const": "internal", "title": "Internal (nut/hole)"},
                ],
            },
            "size": {
                "type": "string", "title": "Standard size", "default": "auto", "x-solidcraft-section": "Thread",
                "description": "\"From face\": nominal diameter = measured face diameter. "
                               "So model holes and shafts at nominal size (M10 → Ø 10).",
                "oneOf": size_field({"const": "auto", "title": "From face (measure diameter)"}),
            },
            "diameter": DIAMETER,
            "pitch": pitch_field(0),
            "flank": FLANK,
            "flank_angle": FLANK_ANGLE,
            "clearance": {
                "type": "number", "title": "Clearance per side", "unit": "mm", "default": 0.2,
                "minimum": -0.3, "maximum": 1.0, "x-solidcraft-section": "Print fit",
                "description": "Radial clearance. Internal thread: nominal diameter + 2 × clearance, bolt: − 2 × clearance. "
                               "Enter it on ONE of the two parts only (usually the internal thread), the other at 0 – "
                               "otherwise it adds up. Find it with the calibration piece. Negative = interference.",
            },
            "to_bottom": {
                "type": "boolean", "title": "To bottom (blind hole)", "default": True,
                "description": "Internal thread runs all the way to the bottom of a blind hole instead of stopping short.",
            },
            "chamfer": {
                "type": "boolean", "title": "Chamfer both ends", "default": True,
                "description": "Lead-in chamfer at every free thread end: easier to start and "
                               "compensates for first-layer elephant's foot.",
            },
            "length": {
                "type": "number", "title": "Thread length", "unit": "mm", "default": 0, "minimum": 0,
                "description": "0 = whole face.", "x-solidcraft-section": "Advanced",
            },
            "starts": {
                "type": "integer", "title": "Starts", "default": 1, "minimum": 1, "maximum": 8,
                "description": "Multi-start thread: lead per turn = starts × pitch.",
            },
            "hand": {
                "type": "string", "title": "Hand", "default": "right",
                "oneOf": [{"const": "right", "title": "Right-hand"}, {"const": "left", "title": "Left-hand"}],
            },
        },
    },
}

calibration = {
    "name": "calibration",
    "effect": "edit",
    "slots": [{"kind": "ribbon", "name": "Model", "label": "Create calibration piece"}],
    "input_schema": {
        "title": "Create calibration piece",
        "type": "object",
        "x-solidcraft-field-order": "declared",
        "x-solidcraft-sections": "collapsible",
        "properties": {
            "size": {
                "type": "string", "title": "Standard size", "default": "M10", "x-solidcraft-section": "Thread",
                "oneOf": size_field(None)[1:],
            },
            "diameter": DIAMETER,
            "pitch": pitch_field(0),
            "flank": FLANK,
            "flank_angle": FLANK_ANGLE,
            "clearance_1": {"type": "number", "title": "Nut 1 clearance", "unit": "mm", "default": 0.1,
                            "minimum": -0.3, "maximum": 1.0, "x-solidcraft-section": "Clearance per side",
                            "description": "Nut 1 gets 1 notch in its rim."},
            "clearance_2": {"type": "number", "title": "Nut 2 clearance", "unit": "mm", "default": 0.2,
                            "minimum": -0.3, "maximum": 1.0, "description": "Nut 2 gets 2 notches in its rim."},
            "clearance_3": {"type": "number", "title": "Nut 3 clearance", "unit": "mm", "default": 0.3,
                            "minimum": -0.3, "maximum": 1.0, "description": "Nut 3 gets 3 notches in its rim."},
            "bolt_clearance": {"type": "number", "title": "Bolt clearance", "unit": "mm", "default": 0,
                               "minimum": -0.3, "maximum": 1.0,
                               "description": "Undersize of the test bolt per side (0 = nominal, recommended)."},
            "bolt_length": {"type": "number", "title": "Bolt length", "unit": "mm", "default": 0,
                            "minimum": 0, "description": "0 = automatic (nut height + 6 pitches).", "maximum": 300,
                            "x-solidcraft-section": "Placement"},
            "x": {"type": "number", "title": "X", "unit": "mm", "default": 0},
            "y": {"type": "number", "title": "Y", "unit": "mm", "default": 0},
        },
    },
}

COMMON_TAIL = {
    "chamfer": {"type": "boolean", "title": "Chamfer thread ends", "default": True,
                "description": "Lead-in chamfer at the free thread ends: easier to start, compensates for elephant's foot.",
                "x-solidcraft-section": "Advanced"},
    "starts": {"type": "integer", "title": "Starts", "default": 1, "minimum": 1, "maximum": 8,
               "description": "Multi-start thread: lead per turn = starts × pitch."},
    "hand": {"type": "string", "title": "Hand", "default": "right",
             "oneOf": [{"const": "right", "title": "Right-hand"}, {"const": "left", "title": "Left-hand"}]},
    "x": {"type": "number", "title": "X", "unit": "mm", "default": 0},
    "y": {"type": "number", "title": "Y", "unit": "mm", "default": 0},
}

def size_prop():
    return {"type": "string", "title": "Standard size", "default": "M8", "x-solidcraft-section": "Thread",
            "description": "Sets the nominal diameter; head and nut sizes follow ISO 4017/4032 unless you enter them.",
            "oneOf": size_field(None)[1:]}

bolt = {
    "name": "bolt",
    "effect": "edit",
    "slots": [{"kind": "ribbon", "name": "Model", "label": "Create bolt"}],
    "input_schema": {
        "title": "Create bolt",
        "type": "object",
        "x-solidcraft-field-order": "declared",
        "x-solidcraft-sections": "collapsible",
        "properties": {
            "size": size_prop(),
            "diameter": DIAMETER,
            "pitch": pitch_field(0),
            "flank": FLANK,
            "flank_angle": FLANK_ANGLE,
            "clearance": {
                "type": "number", "title": "Clearance per side", "unit": "mm", "default": 0,
                "minimum": -0.3, "maximum": 1.0, "x-solidcraft-section": "Print fit",
                "description": "Radial undersize of the bolt thread (major diameter − 2 × clearance). "
                               "Usually 0 here and your calibrated value on the nut or hole – otherwise both add up.",
            },
            "length": {"type": "number", "title": "Shank length", "unit": "mm", "default": 20, "minimum": 1,
                       "maximum": 1000, "x-solidcraft-section": "Shape", "description": "Length below the head."},
            "thread_length": {"type": "number", "title": "Thread length", "unit": "mm", "default": 0, "minimum": 0,
                              "description": "0 = threaded all the way to the head."},
            "head": {"type": "string", "title": "Head", "default": "hex",
                     "oneOf": [{"const": "hex", "title": "Hex head"},
                               {"const": "knurled", "title": "Knurled thumb head"},
                               {"const": "none", "title": "No head (threaded rod)"}]},
            "head_width": {"type": "number", "title": "Head width", "unit": "mm", "default": 0, "minimum": 0,
                           "description": "0 = automatic (ISO width across flats for hex heads)."},
            "head_height": {"type": "number", "title": "Head height", "unit": "mm", "default": 0, "minimum": 0,
                            "description": "0 = automatic (ISO head height for hex heads)."},
            **COMMON_TAIL,
        },
    },
}

nut = {
    "name": "nut",
    "effect": "edit",
    "slots": [{"kind": "ribbon", "name": "Model", "label": "Create nut"}],
    "input_schema": {
        "title": "Create nut",
        "type": "object",
        "x-solidcraft-field-order": "declared",
        "x-solidcraft-sections": "collapsible",
        "properties": {
            "size": size_prop(),
            "diameter": DIAMETER,
            "pitch": pitch_field(0),
            "flank": FLANK,
            "flank_angle": FLANK_ANGLE,
            "clearance": {
                "type": "number", "title": "Clearance per side", "unit": "mm", "default": 0.2,
                "minimum": -0.3, "maximum": 1.0, "x-solidcraft-section": "Print fit",
                "description": "Radial clearance of the nut thread (major diameter + 2 × clearance). "
                               "Enter the value you found with the calibration piece; keep the bolt at 0.",
            },
            "shape": {"type": "string", "title": "Shape", "default": "hex", "x-solidcraft-section": "Shape",
                      "oneOf": [{"const": "hex", "title": "Hex nut"}, {"const": "knurled", "title": "Knurled thumb nut"}]},
            "width": {"type": "number", "title": "Width", "unit": "mm", "default": 0, "minimum": 0,
                      "description": "0 = automatic (ISO width across flats for hex nuts)."},
            "height": {"type": "number", "title": "Height", "unit": "mm", "default": 0, "minimum": 0,
                       "description": "0 = automatic (ISO nut height, at least two pitches)."},
            **COMMON_TAIL,
        },
    },
}

manifest = {
    "id": "print-threads",
    "name": "Print Threads with Clearance",
    "version": VERSION,
    "description": "FDM threads that fit: thread existing holes and shafts or create bolts and nuts, with 90° flanks "
                   "that print without supports, clearance per side, blind holes to the bottom, chamfers and a calibration piece.",
    "capabilities": ["commands@0.2"],
    "runtime": {
        "module": "print-threads.wasm",
        "commands": ["model.faces", "inspect.classify_points", "solid.cylinder", "solid.thread",
                     "sketch.create", "sketch.polygon.circumscribed", "sketch.finish", "solid.extrude",
                     "plugin.preview", "view.fit"],
        "entries": [thread, bolt, nut, calibration],
        "ribbon_groups": [{"label": "Print Threads", "entries": ["thread", "bolt", "nut", "calibration"]}],
        "limits": {"fuel": 2000000000, "memory_mib": 32, "deadline_ms": 20000},
    },
}

out = pathlib.Path(__file__).parent / "package" / "print-threads" / "plugin.json"
out.parent.mkdir(parents=True, exist_ok=True)
out.write_text(json.dumps(manifest, ensure_ascii=False, indent=2), encoding="utf-8")
print(out)
