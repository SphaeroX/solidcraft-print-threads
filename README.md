# Print Threads with Clearance – SolidCraft plugin

![Calibration piece: bolt and three test nuts](docs/cover.png)

**FDM threads that fit.** SolidCraft's thread tool has no clearance setting: tolerance classes such as 6g only change the label, not the geometry. A bolt and a hole with the same nominal size therefore bind when 3D-printed, and 60° flanks overhang steeply.

This plugin cuts **modeled V threads with adjustable clearance and 90° flanks** (45° overhangs, prints without supports) – into **existing holes** and onto existing shafts and pins – and generates **bolts and nuts** with your own settings.

## Print thread on face

1. Model the hole or shaft as usual at **nominal size** (for M10 a hole or shaft of Ø 10).
2. Choose *Print Threads → Print thread on face* and click the **hole wall** or **shaft surface** – near the end where the thread should start.
3. Done. The plugin
   - detects whether it is an internal or external thread and measures the diameter,
   - creates a custom thread (e.g. `Custom 10.4x2.25x90`) with *Modeled* switched on,
   - adds 2 × clearance to the nominal diameter of an internal thread (and subtracts 2 × clearance on a bolt),
   - runs the thread **to the bottom** of blind holes,
   - adds **chamfers at both free ends** (easy start, compensates for elephant's foot),
   - checks that enough **flank engagement** is left after the clearance, and warns or stops otherwise.

| Option | Default | Meaning |
|---|---|---|
| Thread type | automatic | internal/external; set by hand only if detection is unsure |
| Standard size | From face | nominal diameter = measured face diameter, or M3 … M24 / custom |
| Pitch | 0 = automatic | 60°: ISO coarse pitch; 90°: 1.5× (M10 → 2.25 mm) so the flat profile has enough engagement |
| Flank angle | 90° | 90° print-optimised, 60° ISO, or custom (20–90°) |
| Clearance per side | 0.2 mm | radial; enter it **on one of the two parts only** (usually the internal thread), the other at 0 |
| To bottom | on | blind-hole thread down to the bottom of the hole |
| Chamfer both ends | on | lead-in chamfer at every free thread end |
| Thread length, starts, hand | whole face, 1, right | advanced |

![Existing blind hole Ø 10 and through hole Ø 8 with print threads](docs/threads-in-holes.png)

## Create bolt / Create nut

![Hex and knurled bolts and nuts](docs/bolts-and-nuts.png)

Generates a printable bolt or nut with your own settings: size (M3 … M24 or any diameter), pitch, flank angle, clearance, length and shape.

| Option | Bolt | Nut |
|---|---|---|
| Clearance per side | 0 mm (undersize of the bolt) | 0.2 mm (oversize of the nut) – enter your calibrated value here |
| Shape | hex head (ISO 4017 sizes), knurled thumb head, or no head (threaded rod) | hex nut (ISO 4032 sizes) or knurled thumb nut |
| Size | shank length, thread length (0 = to the head), head width/height (0 = ISO) | width, height (0 = ISO, at least two pitches) |
| Thread | standard size or custom diameter, pitch (0 = automatic), flank angle, starts, hand | same |

Bolt and nut fit each other when they use the same size, pitch and flank angle. Put the clearance on one of them only (usually the nut). Both are created standing on the build plate, ready to print without supports.

## Create calibration piece

The right clearance depends on printer, nozzle, material and layer height. *Create calibration piece* makes one bolt (nominal size) and three test nuts with **0.1 / 0.2 / 0.3 mm** clearance per side (adjustable). Nut *n* has *n* notches in its rim; the bolt head and nuts have grip notches.

Print upright with the same settings as the real part. The nut with the smallest clearance that turns on easily by hand gives the value for *Clearance per side*.

## Notes

- 90° threads only mate with 90° counterparts. Choose 60° for metal screws and nuts.
- Bolt and nut need the same pitch and flank angle.
- Change a thread through its thread feature in the timeline, not by applying the plugin again.
- FDM threads below Ø 5 mm carry very little load.

## Permissions

SolidCraft commands only, no file or network access:
`model.faces` and `inspect.classify_points` (measure the face, detect inside/outside), `solid.thread` (cut the thread), `solid.cylinder` (calibration piece), `plugin.preview` (fast preview), `view.fit` (fit the view).

## Build

```powershell
cargo build --release --target wasm32-unknown-unknown
wasm-tools component new target/wasm32-unknown-unknown/release/print_threads.wasm -o package/print-threads/print-threads.wasm
python gen_manifest.py
solidcraft-cli plugin check package/print-threads
```

Tested with SolidCraft 0.58.0. Licence: MIT, see [LICENSE](LICENSE).
