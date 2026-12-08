#!/usr/bin/env python3
"""Writes foil-forge/plugin.json. The section and operating-condition fields are shared by all
entries, so they are generated here instead of being copied by hand."""
import json, os, sys

VERSION = "0.1.0"
here = os.path.dirname(os.path.abspath(__file__))
out = os.path.join(here, "..", "foil-forge", "plugin.json")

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
    purposes = [("lifting", "Tragend (Flügel, Hydrofoil, Blatt)")]
    if allow_symmetric:
        purposes.append(("symmetric", "Symmetrisch (Strebe, Ruder, Kiel, Mast)"))
    lifting = {"all": [AUTO, {"field": "purpose", "eq": "lifting"}]}
    cl = num("Auslegungs-Auftriebsbeiwert Ca", design_cl_default, minimum=-0.5, maximum=1.6,
             desc="Auftriebsbeiwert im Auslegungspunkt. Bei NACA-Code: der Punkt, an dem Anstellwinkel und Druckspitze berichtet werden.")
    if not cl_always:
        cl["x-solidcraft-visible-when"] = {"any": [lifting, {"field": "section_source", "eq": "naca"}]}
    return {
        "section_source": choice("Profil", "auto", [("auto", "Automatisch auslegen"), ("naca", "NACA-Code eingeben")],
                                 desc="Automatisch: sucht unter den NACA-4-Ziffern-Profilen das mit der niedrigsten Saugspitze über Ca ±0,3 für Ihre Bedingungen.",
                                 section="Profil"),
        "naca": {"type": "string", "title": "NACA-Code", "default": "2412", "minLength": 4, "maxLength": 10,
                 "description": "4-stellig (z. B. 2412, 0012) oder 5-stellig (z. B. 23012).",
                 "x-solidcraft-visible-when": {"field": "section_source", "eq": "naca"}},
        "purpose": choice("Verwendung", "lifting", purposes, **{"x-solidcraft-visible-when": AUTO}),
        "design_cl": cl,
        "t_min": num("Mindestdicke", 8, unit="%", minimum=3, maximum=30, **{"x-solidcraft-visible-when": AUTO}),
        "t_max": num("Höchstdicke", 15, unit="%", minimum=3, maximum=30, **{"x-solidcraft-visible-when": AUTO}),
    }

def condition_fields(speed_title="Geschwindigkeit", speed_default=15):
    return {
        "medium": choice("Medium", "air", [("air", "Luft"), ("fresh_water", "Süßwasser"), ("sea_water", "Salzwasser")],
                         section="Einsatzbedingungen"),
        "speed": num(speed_title, speed_default, unit="m/s", minimum=0.1, maximum=300),
        "temperature": num("Temperatur", 15, unit="°C", minimum=-40, maximum=60),
        "altitude": num("Höhe über NN", 0, unit="m", minimum=0, maximum=20000,
                        **{"x-solidcraft-visible-when": {"field": "medium", "eq": "air"}}),
        "depth": num("Tauchtiefe", 0.5, unit="m", minimum=0, maximum=1000,
                     desc="Tiefe unter der Oberfläche; bestimmt mit der Geschwindigkeit die Kavitationszahl.",
                     **{"x-solidcraft-visible-when": WATER}),
    }

def schema(title, desc, *groups):
    props = {}
    for g in groups:
        props.update(g)
    return {"type": "object", "title": title, "description": desc,
            "x-solidcraft-field-order": "declared", "x-solidcraft-sections": "collapsible",
            "properties": props}

points = {"points": integer("Punkte je Profilseite", 60, 20, 200,
                            desc="Mehr Punkte: genauere Nase, größere Skizze.", section="Ausgabe")}

profile = schema(
    "Profil einfügen",
    "Fügt einen Profilschnitt als geschlossene Skizze ein (Spline plus Hinterkantenlinie), bereit zum Extrudieren oder Loften.",
    {"chord": num("Profiltiefe", 100, unit="mm", minimum=0.1, section="Geometrie"),
     "plane": choice("Ebene", "XZ", [("XZ", "XZ (Spannweite entlang Y)"), ("XY", "XY"), ("YZ", "YZ")]),
     "offset": num("Abstand von der Ebene", 0, unit="mm"),
     "angle": num("Anstellwinkel in der Skizze", 0, unit="°", minimum=-90, maximum=90,
                  desc="Positiv senkt die Nase (dreht gegen den Uhrzeigersinn in der Skizzenebene)."),
     "pivot": num("Drehpunkt", 25, unit="% Tiefe", minimum=0, maximum=100,
                  desc="Dieser Punkt der Sehne liegt im Skizzenursprung; um ihn wird gedreht."),
     "flip": {"type": "boolean", "title": "Spiegeln (Wölbung nach unten)", "default": False}},
    section_fields(0.4), condition_fields(), points)

wing = schema(
    "Flügel / Finne / Strebe",
    "Profilschnitte entlang der Spannweite (+Y), per Loft zu einem Körper verbunden. Sehne entlang +X, Dicke entlang Z.",
    {"root_chord": num("Wurzeltiefe", 200, unit="mm", minimum=0.1, section="Grundriss"),
     "tip_chord": num("Randtiefe", 120, unit="mm", minimum=0.1,
                      desc="Bei elliptischem Grundriss die kleinste Tiefe an der Spitze."),
     "span": num("Halbspannweite / Länge", 600, unit="mm", minimum=1),
     "planform": choice("Grundriss", "tapered", [("tapered", "Trapez (linear)"), ("elliptic", "Elliptisch")]),
     "sweep": num("Pfeilung (25-%-Linie)", 0, unit="°", minimum=-59, maximum=59),
     "washout": num("Schränkung an der Spitze", 0, unit="°", minimum=-15, maximum=15,
                    desc="Positiv senkt die Nase zur Spitze hin (Abrissreserve außen)."),
     "dihedral": num("V-Form", 0, unit="°", minimum=-44, maximum=44),
     "sections": integer("Schnitte", 5, 2, 12, desc="Anzahl der Profilschnitte je Seite."),
     "mirror": {"type": "boolean", "title": "Gespiegelt (ganzer Flügel)", "default": False},
     "body_name": {"type": "string", "title": "Körpername", "default": "Flügel", "minLength": 1, "maxLength": 60}},
    section_fields(0.4), condition_fields(), points)

rotor = schema(
    "Rotorblatt: Turbine / Propeller",
    "Blätter um die Z-Achse mit Nabe. Turbine: optimale Tiefe und Verwindung nach Schmitz. Propeller: Steigung aus Drehzahl und Fahrt.",
    {"kind": choice("Art", "turbine", [("turbine", "Turbine (Wind, Wasser)"), ("propeller", "Propeller")], section="Rotor"),
     "blades": integer("Blattzahl", 3, 1, 6),
     "radius": num("Radius (Spitze)", 500, unit="mm", minimum=1),
     "hub_radius": num("Nabenradius", 50, unit="mm", minimum=0.1),
     "hub": {"type": "boolean", "title": "Nabe erzeugen", "default": True},
     "tsr": num("Schnelllaufzahl λ", 6, minimum=1, maximum=12,
                desc="Blattspitzengeschwindigkeit / Anströmgeschwindigkeit. Wind: 5–8, Wasser: 3–6.",
                **{"x-solidcraft-visible-when": {"field": "kind", "eq": "turbine"}}),
     "rpm": num("Drehzahl", 3000, unit="1/min", minimum=1,
                **{"x-solidcraft-visible-when": {"field": "kind", "eq": "propeller"}}),
     "max_chord": num("Größte Blatttiefe", 60, unit="mm", minimum=0.1,
                      **{"x-solidcraft-visible-when": {"field": "kind", "eq": "propeller"}}),
     "sections": integer("Schnitte je Blatt", 8, 3, 10),
     "body_name": {"type": "string", "title": "Körpername", "default": "Rotor", "minLength": 1, "maxLength": 60}},
    section_fields(0.8, allow_symmetric=False, cl_always=True),
    condition_fields("Anströmung / Fahrt", 8), points)
# A blade needs a lifting section; its lift coefficient also sets the turbine chord.
rotor["properties"]["design_cl"]["minimum"] = 0.2
rotor["properties"]["design_cl"]["maximum"] = 1.4

analyze = schema(
    "Profil analysieren",
    "Berechnet Reynoldszahl, Auftrieb, Druckspitze und Kavitation für ein Profil, ohne Geometrie zu erzeugen.",
    {"chord": num("Profiltiefe", 100, unit="mm", minimum=0.1, section="Geometrie")},
    section_fields(0.4), condition_fields())
analyze["x-solidcraft-preview"] = False

commands = ["sketch.create", "sketch.spline.fit_point", "sketch.line", "sketch.finish", "solid.loft", "solid.cylinder"]
slot = [{"kind": "ribbon", "name": "Model"}]
manifest = {
    "id": "foil-forge",
    "name": "Foil Forge",
    "version": VERSION,
    "description": "Tragflächen-, Hydrofoil-, Streben- und Rotorblattprofile: NACA 4/5-stellig, automatische Profilwahl per Panelverfahren, Flügel- und Blattgenerator.",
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
