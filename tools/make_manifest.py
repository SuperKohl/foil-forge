#!/usr/bin/env python3
"""Writes the plugin manifest: foil-forge/plugin.json (German) or, with `en`, foil-forge-en/plugin.json
(English). SolidCraft shows manifest texts as they are and gives plugins no UI language, so each
language is its own package with the same id: installing one replaces the other. The section and
operating-condition fields are shared by all entries, so they are generated here instead of being
copied by hand.

usage: make_manifest.py [de|en]"""
import json, os, sys

VERSION = "1.0.0"
LANG = sys.argv[1] if len(sys.argv) > 1 else "de"
if LANG not in ("de", "en"):
    sys.exit("usage: make_manifest.py [de|en]")
here = os.path.dirname(os.path.abspath(__file__))
out = os.path.join(here, "..", "foil-forge" if LANG == "de" else "foil-forge-en", "plugin.json")

def T(de, en):
    """The text in the package's language."""
    return en if LANG == "en" else de

def num(title, default, unit=None, minimum=None, maximum=None, desc=None, section=None, **extra):
    f = {"type": "number", "title": title, "default": default}
    if unit: f["unit"] = unit
    if minimum is not None: f["minimum"] = minimum
    if maximum is not None: f["maximum"] = maximum
    if desc: f["description"] = desc
    if section is not None: f["x-solidcraft-section"] = section
    f.update(extra)
    return f

def integer(title, default, minimum, maximum, desc=None, section=None, **extra):
    f = {"type": "integer", "title": title, "default": default, "minimum": minimum, "maximum": maximum}
    if desc: f["description"] = desc
    if section is not None: f["x-solidcraft-section"] = section
    f.update(extra)
    return f

def choice(title, default, options, desc=None, section=None, **extra):
    f = {"type": "string", "title": title, "default": default,
         "oneOf": [{"const": c, "title": t} for c, t in options]}
    if desc: f["description"] = desc
    if section is not None: f["x-solidcraft-section"] = section
    f.update(extra)
    return f

AUTO = {"field": "section_source", "eq": "auto"}
WATER = {"field": "medium", "in": ["fresh_water", "sea_water"]}

def section_fields(design_cl_default, allow_symmetric=True, cl_always=False):
    purposes = [("lifting", T("Tragend (Flügel, Hydrofoil, Blatt)", "Lifting (wing, hydrofoil, blade)"))]
    if allow_symmetric:
        purposes.append(("symmetric", T("Symmetrisch (Strebe, Ruder, Kiel, Mast)", "Symmetric (strut, rudder, keel, mast)")))
    lifting = {"all": [AUTO, {"field": "purpose", "eq": "lifting"}]}
    cl = num(T("Auslegungs-Auftriebsbeiwert Ca", "Design lift coefficient Cl"), design_cl_default, minimum=-0.5, maximum=1.6,
             desc=T("Auftriebsbeiwert im Auslegungspunkt. Bei NACA-Code: der Punkt, an dem Anstellwinkel und Druckspitze berichtet werden.", "Lift coefficient at the design point. With a NACA code: the point at which angle of attack and pressure peak are reported."))
    if not cl_always:
        cl["x-solidcraft-visible-when"] = {"any": [lifting, {"field": "section_source", "eq": "naca"}]}
    return {
        "section_source": choice(T("Profil", "Section"), "auto", [("auto", T("Automatisch auslegen", "Design automatically")), ("naca", T("NACA-Code eingeben", "Enter NACA code"))],
                                 desc=T("Automatisch: sucht unter den NACA-4-Ziffern-Profilen das mit der niedrigsten Saugspitze über Ca ±0,3 für Ihre Bedingungen.", "Automatic: searches the NACA 4-digit sections for the one with the lowest suction peak over Cl ±0.3 for your conditions."),
                                 section=T("Profil", "Section")),
        "naca": {"type": "string", "title": T("NACA-Code", "NACA code"), "default": "2412", "minLength": 4, "maxLength": 10,
                 "description": T("4-stellig (z. B. 2412, 0012) oder 5-stellig (z. B. 23012).", "4-digit (e.g. 2412, 0012) or 5-digit (e.g. 23012)."),
                 "x-solidcraft-visible-when": {"field": "section_source", "eq": "naca"}},
        "purpose": choice(T("Verwendung", "Use"), "lifting", purposes, **{"x-solidcraft-visible-when": AUTO}),
        "design_cl": cl,
        "t_min": num(T("Mindestdicke", "Minimum thickness"), 8, unit="%", minimum=3, maximum=30, **{"x-solidcraft-visible-when": AUTO}),
        "t_max": num(T("Höchstdicke", "Maximum thickness"), 15, unit="%", minimum=3, maximum=30, **{"x-solidcraft-visible-when": AUTO}),
    }

def condition_fields(speed_title=None, speed_default=15):
    speed_title = speed_title or T("Geschwindigkeit", "Speed")
    return {
        "medium": choice("Medium", "air", [("air", T("Luft", "Air")), ("fresh_water", T("Süßwasser", "Fresh water")), ("sea_water", T("Salzwasser", "Sea water"))],
                         section=T("Einsatzbedingungen", "Operating conditions")),
        "speed": num(speed_title, speed_default, unit="m/s", minimum=0.1, maximum=300),
        "temperature": num(T("Temperatur", "Temperature"), 15, unit="°C", minimum=-40, maximum=60),
        "altitude": num(T("Höhe über NN", "Altitude"), 0, unit="m", minimum=0, maximum=20000,
                        **{"x-solidcraft-visible-when": {"field": "medium", "eq": "air"}}),
        "depth": num(T("Tauchtiefe", "Depth"), 0.5, unit="m", minimum=0, maximum=1000,
                     desc=T("Tiefe unter der Oberfläche; bestimmt mit der Geschwindigkeit die Kavitationszahl.", "Depth below the surface; with the speed it sets the cavitation number."),
                     **{"x-solidcraft-visible-when": WATER}),
    }

def schema(title, desc, *groups):
    props = {}
    for g in groups:
        props.update(g)
    return {"type": "object", "title": title, "description": desc,
            "x-solidcraft-field-order": "declared", "x-solidcraft-sections": "collapsible",
            "properties": props}

points = {"points": integer(T("Punkte je Profilseite", "Points per side"), 60, 20, 200,
                            desc=T("Mehr Punkte: genauere Nase, größere Skizze.", "More points: a more accurate nose, a larger sketch."), section=T("Ausgabe", "Output"))}

profile = schema(
    T("Profil einfügen", "Insert foil section"),
    T("Fügt einen Profilschnitt als geschlossene Skizze ein (Spline plus Hinterkantenlinie), bereit zum Extrudieren oder Loften.", "Inserts a foil section as a closed sketch (spline plus trailing-edge line), ready to extrude or loft."),
    {"chord": num(T("Profiltiefe", "Chord"), 100, unit="mm", minimum=0.1, section=T("Geometrie", "Geometry")),
     "plane": choice(T("Ebene", "Plane"), "XZ", [("XZ", T("XZ (Spannweite entlang Y)", "XZ (span along Y)")), ("XY", "XY"), ("YZ", "YZ")]),
     "offset": num(T("Abstand von der Ebene", "Offset from plane"), 0, unit="mm"),
     "angle": num(T("Anstellwinkel in der Skizze", "Angle in the sketch"), 0, unit="°", minimum=-90, maximum=90,
                  desc=T("Positiv senkt die Nase (dreht gegen den Uhrzeigersinn in der Skizzenebene).", "Positive lowers the nose (turns counter-clockwise in the sketch plane).")),
     "pivot": num(T("Drehpunkt", "Pivot"), 25, unit=T("% Tiefe", "% chord"), minimum=0, maximum=100,
                  desc=T("Dieser Punkt der Sehne liegt im Skizzenursprung; um ihn wird gedreht.", "This point of the chord sits at the sketch origin; the section turns about it.")),
     "flip": {"type": "boolean", "title": T("Spiegeln (Wölbung nach unten)", "Flip (camber downwards)"), "default": False}},
    section_fields(0.4), condition_fields(), points)

wing = schema(
    T("Flügel / Finne / Strebe", "Wing / fin / strut"),
    T("Profilschnitte entlang der Spannweite (+Y), per Loft zu einem Körper verbunden. Sehne entlang +X, Dicke entlang Z.", "Sections along the span (+Y), lofted into one body. Chord along +X, thickness along Z."),
    {"root_chord": num(T("Wurzeltiefe", "Root chord"), 200, unit="mm", minimum=0.1, section=T("Grundriss", "Planform")),
     "tip_chord": num(T("Randtiefe", "Tip chord"), 120, unit="mm", minimum=0.1,
                      desc=T("Bei elliptischem Grundriss die kleinste Tiefe an der Spitze.", "With an elliptic planform, the smallest chord at the tip.")),
     "span": num(T("Halbspannweite / Länge", "Half span / length"), 600, unit="mm", minimum=1),
     "planform": choice(T("Grundriss", "Planform"), "tapered", [("tapered", T("Trapez (linear)", "Tapered (linear)")), ("elliptic", T("Elliptisch", "Elliptic"))]),
     "sweep": num(T("Pfeilung (25-%-Linie)", "Sweep (quarter-chord line)"), 0, unit="°", minimum=-59, maximum=59),
     "washout": num(T("Schränkung an der Spitze", "Washout at the tip"), 0, unit="°", minimum=-15, maximum=15,
                    desc=T("Positiv senkt die Nase zur Spitze hin (Abrissreserve außen).", "Positive lowers the nose towards the tip (stall margin outboard).")),
     "dihedral": num(T("V-Form", "Dihedral"), 0, unit="°", minimum=-44, maximum=44),
     "sections": integer(T("Schnitte", "Sections"), 5, 2, 12, desc=T("Anzahl der Profilschnitte je Seite.", "Number of sections per side.")),
     "mirror": {"type": "boolean", "title": T("Gespiegelt (ganzer Flügel)", "Mirrored (whole wing)"), "default": False},
     "body_name": {"type": "string", "title": T("Körpername", "Body name"), "default": T("Flügel", "Wing"), "minLength": 1, "maxLength": 60}},
    section_fields(0.4), condition_fields(), points)

rotor = schema(
    T("Rotorblatt: Turbine / Propeller", "Rotor blade: turbine / propeller"),
    T("Blätter um die Z-Achse mit Nabe. Turbine: optimale Tiefe und Verwindung nach Schmitz. Propeller: Steigung aus Drehzahl und Fahrt.", "Blades about the Z axis with a hub. Turbine: optimum chord and twist after Schmitz. Propeller: pitch from rpm and advance speed."),
    {"kind": choice(T("Art", "Kind"), "turbine", [("turbine", T("Turbine (Wind, Wasser)", "Turbine (wind, water)")), ("propeller", "Propeller")], section="Rotor"),
     "blades": integer(T("Blattzahl", "Blades"), 3, 1, 6),
     "radius": num(T("Radius (Spitze)", "Radius (tip)"), 500, unit="mm", minimum=1),
     "hub_radius": num(T("Nabenradius", "Hub radius"), 50, unit="mm", minimum=0.1),
     "hub": {"type": "boolean", "title": T("Nabe erzeugen", "Create hub"), "default": True},
     "tsr": num(T("Schnelllaufzahl λ", "Tip speed ratio λ"), 6, minimum=1, maximum=12,
                desc=T("Blattspitzengeschwindigkeit / Anströmgeschwindigkeit. Wind: 5–8, Wasser: 3–6.", "Blade tip speed / flow speed. Wind: 5–8, water: 3–6."),
                **{"x-solidcraft-visible-when": {"field": "kind", "eq": "turbine"}}),
     "rpm": num(T("Drehzahl", "Rotational speed"), 3000, unit="1/min", minimum=1,
                **{"x-solidcraft-visible-when": {"field": "kind", "eq": "propeller"}}),
     "max_chord": num(T("Größte Blatttiefe", "Largest blade chord"), 60, unit="mm", minimum=0.1,
                      **{"x-solidcraft-visible-when": {"field": "kind", "eq": "propeller"}}),
     "sections": integer(T("Schnitte je Blatt", "Sections per blade"), 8, 3, 10),
     "body_name": {"type": "string", "title": T("Körpername", "Body name"), "default": "Rotor", "minLength": 1, "maxLength": 60}},
    section_fields(0.8, allow_symmetric=False, cl_always=True),
    condition_fields(T("Anströmung / Fahrt", "Flow / advance speed"), 8), points)
# A blade needs a lifting section; its lift coefficient also sets the turbine chord.
rotor["properties"]["design_cl"]["minimum"] = 0.2
rotor["properties"]["design_cl"]["maximum"] = 1.4

analyze = schema(
    T("Profil analysieren", "Analyze foil section"),
    T("Berechnet Reynoldszahl, Auftrieb, Druckspitze und Kavitation für ein Profil, ohne Geometrie zu erzeugen.", "Computes Reynolds number, lift, pressure peak and cavitation for a section, without creating geometry."),
    {"chord": num(T("Profiltiefe", "Chord"), 100, unit="mm", minimum=0.1, section=T("Geometrie", "Geometry"))},
    section_fields(0.4), condition_fields())
analyze["x-solidcraft-preview"] = False

commands = ["sketch.create", "sketch.spline.fit_point", "sketch.line", "sketch.finish", "solid.loft", "solid.cylinder"]
slot = [{"kind": "ribbon", "name": "Model"}]
manifest = {
    "id": "foil-forge",
    "name": "Foil Forge",
    "version": VERSION,
    "description": T("Tragflächen-, Hydrofoil-, Streben- und Rotorblattprofile: NACA 4/5-stellig, automatische Profilwahl per Panelverfahren, Flügel- und Blattgenerator.", "Wing, hydrofoil, strut and rotor blade sections: NACA 4/5-digit, automatic section choice with a panel method, wing and blade generator."),
    "capabilities": ["commands@0.2"],
    "runtime": {
        "module": "foil-forge.wasm",
        "commands": commands,
        "entries": [
            {"name": "profile", "effect": "edit", "input_schema": profile, "slots": slot},
            {"name": "wing", "effect": "edit", "input_schema": wing, "slots": slot},
            {"name": "rotor", "effect": "edit", "input_schema": rotor, "slots": slot},
            {"name": "analyze", "effect": "read", "input_schema": analyze, "slots": slot},
        ],
        "limits": {"fuel": 20000000000, "memory_mib": 32, "deadline_ms": 20000},
    },
}
text = json.dumps(manifest, ensure_ascii=False, indent=1)
size = len(text.encode())
if size > 16384:
    # The manifest has a 16 KiB cap; fall back to compact form.
    text = json.dumps(manifest, ensure_ascii=False, separators=(",", ":"))
    size = len(text.encode())
if size > 16384:
    sys.exit(f"manifest is {size} bytes, over the 16 KiB cap")
open(out, "w").write(text + "\n")
print(f"wrote {out} ({size} bytes)")
