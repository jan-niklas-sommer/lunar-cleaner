# E129/E130 – exakte Authoring-Maße für Claude (keine neue Modellkunst)

**Quelle:** produktive `WorkshopState::from_frozen(...).plan()` und `HangarState::from_frozen(...).plan()` zusammen mit dem tatsächlichen `StationCollision::workshop/hangar`, dem aktuellen Importvertrag in `src/models/home_base.rs` und der echten E81-HomeBase-Basis. Keine Nachzeichnung aus Screenshots, keine geschätzten Maße, keine fertigen GLBs und kein bezahlter Bau werden behauptet. Die ursprünglichen Modelllücken in [E129-E130-E135-E136-art-gates.md](E129-E130-E135-E136-art-gates.md) bleiben bestehen.

## Export (ein CPU-Test, kein Spielstart oder GPU)

`tools/station_authoring/export.rs` ist **test-only**. Der Hauptagent bindet ausschließlich zur nächsten zentralen CPU-Kompilation diese Zeile in der bestehenden Modul-Registrierung ein:

```rust
#[cfg(test)]
#[path = "../tools/station_authoring/export.rs"]
mod station_authoring_export;
```

Aus der tatsächlichen neuen Test-EXE des kombinierten Spielstandes einmal gezielt starten; dieser explizit ignorierte Export blockiert keine gewöhnliche Testserie. In einer eigenen, neuen Ausgabe-Wurzel, ohne echte Saves:

```powershell
$proof = 'C:/dev/<neuer-industry-authoring-proof>'
New-Item -ItemType Directory -Path $proof
& '<zentral-kompilierte-eisplanet-tests.exe>' --ignored --exact station_authoring_export::e129_e130_export_actual_authoring_contract --nocapture 2>&1 | Tee-Object -FilePath "$proof/authoring-test.log"
python -B tools/station_authoring/extract.py "$proof/authoring-test.log" --out "$proof/station-authoring.toml"
```

Der Test baut **wirklich** eine neue lokale Solo-Runde, Seed `42`, das tatsächlich eingefrorene Standardprofil aus `assets/balancing.toml` und `assets/campaign-profiles/standard.toml`, unangetastetes Startgeld, reale kanonische Plane/Relief/Startquelle/-felder. Er nimmt zuerst ausschließlich den resultierenden Stock-Survey und die echten verfügbaren Pfade auf. Für die anderen Layoutvarianten prüft derselbe tatsächliche Selector separate, ausdrücklich künstliche Gas-Ausschlusspunkte aus den bereits vermessenen kanonischen Flächen dieser Welt. Das erzeugt **keine** anderen realen Seed42-Quellen oder bezahlten Zustände und greift nie auf die echte GasNetwork-Ressource schreibend zu. Nur tatsächlich erlaubte Layoutberechnungen kommen in die Ausgabe. Die sechs Runtime-Namen werden vollständig überprüft; ein fehlendes Layout wird sichtbar als fehlend gemeldet, nicht durch eine geometrische Erfindung ergänzt. Regelmäßige Spielabläufe, bestehende Modellfreigaben, Ledger, Tick und VolumeAccounting bleiben unverändert. Bei einem legitimen partiellen Ergebnis kann `--allow-partial` ausdrücklich die Messung der tatsächlich vorkommenden Varianten sichern; sie ist dann als partiell markiert und keine Komplettabnahme.

## Inhalt der portablen TOML

`metadata` trägt Welt-/Profilidentität, exakte reale E81-Basis (rechts, oben, hinten, absolute Wurzel, Quaternion), Radius, tatsächliche Starterbett-Tiefe/Radius/Steigung, alle HomeBase-Abmessungen, Dateifingerprints der tatsächlichen Quellverträge, die Importtoleranzen. Die `stock_*`-Zeilen bezeichnen nur das echte Standard-Seed42-Ergebnis; pro `surveys`-Eintrag ist klar gekennzeichnet, welcher Assetpfad aus diesem echten Stock-Survey stammt und für welchen eine abgegrenzte Gas-Clearance-Fixture erforderlich war. `source_case` ist kein Live-Freigabesignal. Die Quell-Fingerprints sind hexadezimale FNV1a64 über die tatsächlichen kompilierten Dateien bzw. Postcard-Profile; das Extraktionswerkzeug meldet zusätzlich SHA256 der vollständigen ausgelieferten TOML.

Für jeden tatsächlichen `[[model_assets]]`-Eintrag:

- `asset_path`: exakt `models/home_base/workshop_right.glb`, `workshop_left.glb`, `hangar_left.glb`, `hangar_right.glb`, `hangar_rear_left.glb`, `hangar_rear_right.glb`, entsprechend eigener tatsächlich erlaubter Berechnung. Asset-relative Pfade, keine Schreiboperation an `assets/`.
- `marker_translations_xyz_m`: **38** eindeutige Werkstatt- bzw. **61** Hangar-Marker. Jedes benannte Empty mit seiner tatsächlichen E81-relativen XYZ-Translation (inklusive `Zone_*_Min/Max`, `Bay_*_*_Min/Max`). Keine vorgetäuschten Meshes oder importierten Quell-GLB-Messungen. Der aktuelle Importer verlangt die akkumulierten, metrischen lokalen Positionen, nicht eine bestimmte Rotation jedes einzelnen Empty. Als Authoring-Standard direkt unter Wurzel, Rotation Identity/Scale 1, Einheit Meter. Blender Z-up im gewöhnlichen glTF-Export: Spiel-XYZ `(x,y,z)` entspricht Blender `(x,-z,y)`. Keine Weltrotation/Planetenposition ins Modell einbacken; links nicht einfach durch negative Root-Scale erzeugen.
- `measured_zones`: 7 bzw. 14 echte Reservierungs-/Verkehrs-/Bewegungsbereiche. Diese **sind keine Mesh-Collider**. `colliders` enthält ausschließlich die tatsächlich für die Station verlangten 8 bzw. 9 benannten geschlossenen realen Körper mit allen acht Eckpunkten (genau die Schleifenreihenfolge des produktiven Importers), Volumen, Wandflag und AABB. Bei `COL_Ramp` zusätzlich die **echte geneigte Oberflächenformel** `top(z) = slope * z + intercept`, `bottom(z) = top(z) - thickness`. Die acht exportierten Rampenpunkte, nicht der AABB-Hüllquader, dienen als Geometrie-Referenz. Prüftoleranz des existierenden Importers: Marker/Ecken 0,02 m; Collider tatsächlich geschlossen, Dreieckskanten 1 mm gerundet, Volumenfehler höchstens 3% + 0,001 m³.
- `moving_joints`: echte erforderliche `Joint_Lift`, `Joint_GarageDoor` bzw. `Joint_Door_Aircraft/RobotLeft/RobotRight` mit den zugehörigen tatsächlichen unteren/oberen Positionsankern, Achsdelta und Hub, Bewegungsbereich, sichtbaren neutralen Importbedingungen. Wichtig: existierender Importer fordert tatsächlich offene Türflügel und eine bündige Liftruhelage mit echten sichtbaren Meshes. Er spezifiziert **noch keine** exakte Joint-Rotationsmatrix oder vollständige vorgeschriebene Animationsbahn. Daher sind die angegebenen empfohlenen Pivot-Lokationen explizit aus den exakten Positionsmarkern abgeleitete Authoring-Hilfe, nicht eine erfundene Messung oder bereits funktionierende Aktuator-/Motorkollisionsbewegung.
- `hangar_lanes`: reale fünf Stellplätze, Exit- und Center-Marker, Halbbreite und freie Korridore/berths/sweeps. Y der Marker ist die kanonische Modellreferenz. E109 liefert die jeweils tatsächliche Bodenhöhe und den Fahrweg; keinen großen Bodenquader in die Freiräume stellen. `contact_specs_z_forward` die tatsächlich eingefrorenen Fahrzeug-/Robot-/Speicher-ContactSpec (eigene +Z-Fahrtrichtung gemäß E109, anders als E81-Hint +Z hinten). `details` reale Roboter-Breiten und bereits geprüfte Flugzeughüllmaß-/Propellersweep-Daten aus dem kanonischen Plan.

## Zuständigkeiten und Prüfnachweis

Claude kann das TOML direkt neben seine Originalarbeit legen und sicher nur die vorgegebenen Maßreferenzen benutzen; die Gestaltung, tatsächlichen sichtbaren tragenden Teile und Bewegungsmechanik bleiben seine Autorarbeit. Existierende Originale nicht kopieren/verändern, keine neuen Whitelist- oder Preis-/Regeländerungen. Die echte spätere E129/E130 Freigabe erfordert native Original-GLB-Importe, exakte Anker/COL-Körper, freie tatsächliche Fahr-/Laufrouten und bezahlte Vertragsintegration wie bisher.

**Ausgeführt:** Python-Extraktionstests 3/3 ohne Fehler (echte UTF-8/UTF-16-Windows-Transkriptgrenzen, Abbruch/Mehrfachausgabe und leere/fremde Assetpfade abgelehnt). Rust-Parser/Format und Diff-Check erfolgreich. **Nicht hier vorgetäuscht:** neuer zentraler Spieltest und daraus erzeugte vollständige numerische Maß-TOML. Erst die Ausführung des obigen test-only Moduls mit den echten Spieltypen liefert diese bestandene Messung. Keine neue GPU-, native Sicht- oder Autorasset-Abnahme.
