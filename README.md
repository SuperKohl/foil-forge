![Foil Forge für SolidCraft: NACA-Profile, Flügel, Rotorblätter](docs/foil-forge.png)

# Foil Forge: Profil-Plugin für SolidCraft

Foil Forge ist ein Plugin für [SolidCraft](https://solidcraft.io) (ab 0.58), das Tragflügel-, Hydrofoil-, Streben- und Rotorblattprofile entwirft und als normale, editierbare SolidCraft-Geometrie einfügt. Die Idee ähnelt Add-ins wie „Airfoil Tools“ für Fusion.

Mehr dazu im Blog: [Foil Forge auf hometeck.de](https://hometeck.de/foil-forge/)

> **English:** Foil Forge designs wing, hydrofoil, strut and rotor blade sections (NACA 4/5-digit, automatic section choice with a panel method) and inserts them as editable SolidCraft geometry. For English menus, forms and reports install `foil-forge-en-<version>.zip` from the [releases](https://github.com/SuperKohl/foil-forge/releases); `foil-forge-<version>.zip` is the German version. Both have the same plugin id, so installing one replaces the other.

Nach der Installation stehen im Menüband **Modell › Plugins** (und im Menü **Plugins**) vier Befehle:

| Befehl | Was er macht |
|---|---|
| **Profil einfügen** | Ein Profilschnitt als geschlossene Skizze (Spline + Hinterkantenlinie) auf XZ, XY oder YZ, mit Tiefe, Anstellwinkel, Drehpunkt und Abstand. Bereit zum Extrudieren oder Loften. |
| **Flügel / Finne / Strebe** | Schnitte entlang der Spannweite (+Y), per Loft zu einem Körper verbunden: Trapez- oder elliptischer Grundriss, Pfeilung, Schränkung, V-Form, optional gespiegelt. |
| **Rotorblatt: Turbine / Propeller** | 1–6 Blätter um die Z-Achse mit Nabe. Turbine: optimale Blatttiefe und Verwindung nach Schmitz für eine Schnelllaufzahl. Propeller: Steigung aus Drehzahl und Fahrt. |
| **Profil analysieren** | Nur Bericht, keine Geometrie: Reynoldszahl, Machzahl, Anstellwinkel für Ca, Druckspitze, Kavitationszahl, reibungsfreie Polare. |

## Profile

- **NACA 4-stellig** (z. B. `2412`, `0012`, `4415`) und **NACA 5-stellig** mit Standard-Skelettlinie (`23012`, `23015`, …; reflexe 5-Steller wie `23112` werden nicht unterstützt).
- **Automatisch auslegen:** Aus Medium (Luft, Süß- oder Salzwasser), Temperatur, Geschwindigkeit, Höhe bzw. Tauchtiefe, Profiltiefe und Auslegungs-Auftriebsbeiwert sucht das Plugin unter NACA-4-Ziffern-Profilen (Wölbung 0–6 %, Wölbungsrücklage 30–50 %, Dicke im erlaubten Bereich) dasjenige, dessen **höchste Saugspitze über Ca ±0,3** am niedrigsten bleibt:
  - Die Höchstdicke wird mit der Reynoldszahl begrenzt (8 % bei Re 50 000 bis 15 % ab Re 2 Mio.), dünne Profile funktionieren bei kleinem Re besser.
  - Im Wasser muss die Saugspitze unter der Kavitationszahl σ = (p + ρgh − p_D) / (½ρv²) bleiben. Der Bericht warnt, wenn das im Auslegungspunkt oder im Bereich Ca ±0,3 nicht gelingt.
  - Berechnet wird mit einem reibungsfreien **Hess-Smith-Panelverfahren**. Es sagt Auftrieb und Druckverteilung gut voraus, aber **keinen Widerstand und keinen Strömungsabriss**. Für endgültige Auslegungen die Profile mit XFOIL o. Ä. gegenprüfen.

Beispiele der automatischen Wahl:

| Fall | Ergebnis |
|---|---|
| Modellflugzeug, Luft, 12 m/s, Tiefe 150 mm, Ca 0,5 | NACA 4510 |
| Segelflugzeug, Luft, 30 m/s, Tiefe 900 mm, Ca 0,6 | NACA 5514 |
| Strebe, Salzwasser, 8 m/s, Tiefe 120 mm, symmetrisch | NACA 0013 |
| Hydrofoil, Salzwasser, 10 m/s, Tiefe 120 mm, Ca 0,4 | NACA 3512 |
| Hydrofoil wie oben bei 18 m/s | NACA 3512 + Kavitationswarnung |

## Koordinaten und Vorzeichen

- **Flügel:** Sehne entlang +X (Nase bei kleinerem X), Spannweite entlang +Y, Dicke entlang Z. Gespiegelt reicht der Flügel von −Y bis +Y. Positive Schränkung senkt die Nase zur Spitze hin.
- **Rotor:** Drehachse Z, Blatt 1 entlang +Y. Drehsinn gegen den Uhrzeigersinn, von +Z aus gesehen. Turbine: Anströmung in +Z-Richtung. Propeller: Schub in +Z-Richtung. Für die andere Drehrichtung das Ergebnis spiegeln.
- **Hinterkante:** Wie in der NACA-Definition minimal offen (rund 0,25 % der Tiefe bei 12 % Dicke) und mit einer Linie geschlossen. So ist sie druckbar und fräsbar.

Das Ergebnis besteht aus gewöhnlichen SolidCraft-Features (Skizzen, Loft, Zylinder). Es bleibt editierbar, auch ohne installiertes Plugin. Ein erneuter Aufruf erzeugt neue Geometrie; ein bestehender Körper wird nicht verändert.

## Installation

1. Die passende Sprache von der [Release-Seite](https://github.com/SuperKohl/foil-forge/releases) herunterladen:
   - `foil-forge-1.0.0.zip`: Deutsch
   - `foil-forge-en-1.0.0.zip`: Englisch (Menüs, Formulare, Berichte und Meldungen)

   SolidCraft gibt Plugins weder übersetzbare Menütexte noch die eingestellte Sprache, deshalb gibt es je Sprache ein eigenes Paket. Beide haben dieselbe Plugin-ID: Wer eines installiert, ersetzt das andere.
2. In SolidCraft **Einstellungen › Plugins › Plugin installieren…** wählen und die ZIP-Datei auswählen.
3. Die Bestätigung zeigt Name, Version und Rechte: Das Plugin braucht **keine** Datei-, Netzwerk- oder sonstigen Sonderrechte. Es verwendet nur die Befehle `sketch.create`, `sketch.spline.fit_point`, `sketch.line`, `sketch.finish`, `solid.loft` und `solid.cylinder`.
4. Das Plugin fordert ein Rechenbudget von 20 Mrd. Fuel und 20 s an (die automatische Profilsuche rechnet einige hundert Profile durch). Beides liegt unter den Standardobergrenzen von SolidCraft (100 Mrd. Fuel, 30 s), es muss also nichts umgestellt werden.

Prüfen ohne Installation, falls die SolidCraft-CLI vorhanden ist:

```sh
solidcraft-cli plugin check foil-forge-1.0.0.zip
solidcraft-cli plugin test  foil-forge-1.0.0.zip    # führt die Fälle in tests/ aus
```

## Aus dem Quellcode bauen

Voraussetzungen: Rust (ab 1.85) mit dem Ziel `wasm32-unknown-unknown`.

```sh
cd src
cargo test --release                                    # Profilgeometrie, Panelverfahren, Stoffwerte, Befehlsfolgen
cargo build --release --target wasm32-unknown-unknown --lib
cd ../tools/componentize && cargo build --release      # oder: wasm-tools component new
./target/release/componentize ../../src/target/wasm32-unknown-unknown/release/foil_forge.wasm ../../foil-forge/foil-forge.wasm
cd ../.. && python3 tools/make_manifest.py              # schreibt foil-forge/plugin.json
(cd foil-forge && zip -r ../foil-forge-1.0.0.zip plugin.json foil-forge.wasm tests)
```

Englische Variante: Die Sprache der Berichte und Meldungen wird beim Bauen mit dem Feature `en` gewählt, die der Menüs und Formulare vom Manifest-Generator:

```sh
cd src
cargo test --release --features en
cargo build --release --target wasm32-unknown-unknown --lib --features en --target-dir target/en
../tools/componentize/target/release/componentize target/en/wasm32-unknown-unknown/release/foil_forge.wasm ../foil-forge-en/foil-forge.wasm
cd .. && python3 tools/make_manifest.py en               # schreibt foil-forge-en/plugin.json
(cd foil-forge-en && zip -r ../foil-forge-en-1.0.0.zip plugin.json foil-forge.wasm tests)
```

Neue Texte gehören in beiden Sprachen in den Code: in Rust mit `tr!("deutsch", "english")`, im Manifest mit `T("deutsch", "english")`.

`tools/harness` führt die fertige Komponente in Wasmtime mit einem aufzeichnenden Ersatz-Host aus. Er prüft die Verlinkung gegen die Welt `command-plugin`, die erlaubten Befehle, die offenen Skizzen sowie den Verbrauch an Fuel und Host-Aufrufen:

```sh
cd tools/harness && cargo run --release -- ../../foil-forge rotor '{"kind":"turbine","blades":3}'
```

`src/wit/plugin.wit` ist eine gekürzte Kopie der SolidCraft-Schnittstelle `craft:plugin@0.2.0`. Sie enthält nur die Welt `command-plugin` mit unveränderten Signaturen, weil der WIT-Parser dieser Rust-Version die Panel-Farbnamen (`series-1`) nicht liest.

## Grenzen

- Kein Widerstand, kein Abriss, keine 3D-Effekte (induzierter Widerstand, Spitzenverluste). Die Auftriebsabschätzung des Flügels ist 2D-Profilauftrieb × Fläche.
- Turbinenblatt nach Schmitz ohne Spitzenverlust. Propeller ohne induzierte Geschwindigkeiten (Steigung = Anströmwinkel + Anstellwinkel).
- Pro Aufruf erlaubt SolidCraft 256 Host-Befehle. Daher maximal 12 Schnitte pro Flügelseite und Blattzahl × Schnitte begrenzt (z. B. 6 Blätter × 10 Schnitte).
- Geänderte Parameter bedeuten einen neuen Aufruf (SolidCraft-Plugins haben noch keine eigenen parametrischen Features).

Lizenz: MIT.
