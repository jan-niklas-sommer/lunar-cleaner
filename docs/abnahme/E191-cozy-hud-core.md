# E191 – produktive Feldtasche (Core HUD)

**Stand:** Feature-Integration, technische und native Abnahme durch die zentrale Integration noch ausstehend. Basis `64a4c96`. Nur `src/ui/hud.rs` und dieser Beleg; keine Änderung an Studio-Art, Modellen, Manifest, Save/Netz/Simulation. Die tatsächlichen freigegebenen [Doti-Formen](../studio/cozy/hud/README.md) werden verwendet; ihre vier Studio-Beispiele waren keine Gameplay-Abnahme.

## Anschluss

- **Eine Instanz:** `HudPlugin` bleibt der vorhandene Owner. 27 semantische `HudText`- und 19 `HudNode`-Arten je genau einmal, `WorldHudRoot`, `ToastList`, `EquipmentBadge` und die echten Status-Icons bleiben erhalten. Keine zusätzliche Kamera, kein zusätzliches Lunex-/Studio-HUD, kein Pointer/Focus/Controller-Handler. Alle Art-Träger sind `Pickable::IGNORE`.
- Links: Tasche mit echtem Teamkonto/10-s-Einkommen, darunter das komplette Planetenblatt (inkl. Feldfortschritt, Abtrags-/Flächenmaß, Felder, Bonus, Direkt-/Automatikrest-/Bonus-Einkommen), Preiszettel für das nächste Werkzeug. Unten links echter Stations-/Hinweistext, ausgewähltes Werkzeug mit bestehendem Ausrüstungs-Icon. Rechts unten Probe mit Zielfeld, Abschlussmarke, vorhandener Scanner-Freigabe/Schicht-/Tarif-/Tiefen-/Vorkommensinformation, darunter kontextgebundene Fahrzeug-/Jetpack-Telemetrie einschließlich Speed/Gang/RPM/Last/Tank/Akku/Modus/Spur/Höhe/Reserve. Oben rechts bleibt Glütchens vorhandener Event-/Hint-Slot frei. Keine Kürzung oder erfundene Funk-, Wärme- oder Ressourcendaten.
- Warme Papierfarbe, dunkle Tinte und dunkle rost-/tealfarbene Balken; große Druckgrafiken als 2×-PNG mit Bevy 9-Slice (`max_corner_scale=0.5`): keine Verzerrung der illustrierten Taschen-/Radio-/Icon-Ränder bei Textumbruch. Der Balken ist 228px auf 270px Karten (vorher 266/290); dieselbe `refresh_nodes`-Rechenregel und tatsächliche Abschlussmarke, kein kaufbar-vorzeitig. Retikel unverändert am 50/50-Anker mit symmetrischem 26px-Skin; bei fehlender Grafik bleibt das ursprüngliche Kontrastkreuz sichtbar. Farblich passender, lesbarer Solid-Fallback solange Bilder fehlen/noch laden, keine zweite Ansicht. Beim zugelassenen Asset wird der Fallback transparent.
- Die bestehende kompakte Zielzettel-Umsortierung (<620 logische px) bleibt; der rechte Mess-/Fahr-Dock sitzt am Rand, Hinweise und Werkzeug unten links statt unter der Hand. Toast-Breite nutzt den freien Mittelbereich bei 720p, DPI/Skalierung und Ultrawide. Lange Werte werden umgebrochen, nicht abgeschnitten. Sehr kleine Fenster überlagern ggf. den restlichen Bereich mit einer transienten vollständig umbrochenen Nachricht; tatsächliche Randkollisionen bei 720p / maximaler Skalierung sind nativ zu prüfen.
- `collect`, `reset`, `refresh_target`, `ScannerFrame::reading`, `scan_text`, `refresh_texts`, `refresh_nodes`, `tool_price_text` und `tool_fill_fraction` fachlich unverändert. Kein zweiter `mem::take` der `Toasts`: dieselben deduplizierten fünf Meldungen mit alter Restdauer/Shop-Pause. Der neue Notice-Skin übernimmt den bestehenden `Note.age`-Fade, keine wiederholte Einlaufanimation, kein zusätzlicher Zeit-/Einnahmenpfad. Play/Map/Shop/Pause/Photo/Loading und bestehende Foto-/Status-Katalog-Gates unverändert. Popups bleiben der alte schattierte, auf bestätigtem Abtrag basierende Welttext.

## Exakter Runtime-Assetbedarf für Root/Doti

Nur die acht bereits freigegebenen PNG-Pfade unter `assets/studio/cozy/hud/`:

```
pouch.png
radio.png
instrument.png
scan.png
notice.png
price.png
reticle.png
track.png
```

Zusammen 67.427 Byte laut Studio-Handoff; kein neues Quellbild, keine SVG/Builder, kein zusätzliches Font, keine Trim-Datei. Der bestehende Equipment-/Status-Resolver (einschließlich Tier-Auswahl) bleibt derselbe; 36 logische px für den tatsächlich ausgewählten/benutzten Gegenstand. Manifest-Paketgrenze ausschließlich separat koordinierte zentrale Integration.

## Tests und noch ausstehende native Prüfung

Neu: `cozy_hud_tests` führt in einer echten ECS-World `spawn_hud`, Mode-/Toast-Sichtgates, geladene/fehlende Retikel-Backing, vollständiges Single-Consumption-/Wiederholungs-/Fade-Verhalten und berechnete logische Notice-Bounds aus. Bestehende `affordability_parity_tests` prüfen den realen `Ledger::buy` gegenüber tatsächlichen HUD-Texten und Pixel-Füllung (inkl. E232 Grenzwerte/freie/ungültige Angebote); `volume_display_tests` bewahren Resttiefe/Einheiten/Scanner-Downgrade. Noch **keine eigene Ausführung**: gemeinsam beauftragter Cargo-/GPU-Slot liegt bei Root.

```
cargo test --locked --offline --bin eisplanet ui::hud:: -- --nocapture
```

Native Belegplanung, ausschließlich eingefrorener Produktions-Build + E234-markierte Testwelt, `EISPLANET_REVIEW_PNG` auf echten Outputpfad, identische bereits vorhandene Routen. Root archiviert tatsächlich erzeugte PNG/Logs unter `docs/abnahme/e191-cozy/hud/` bzw. isoliert im Scratch-Review bis zur Sichtfreigabe. Vorgeschlagene konkrete Capture-Namen:

| Pfad (noch nicht vorhanden) | Reale Bedingung |
|---|---|
| `hud/720p-walk.png` | `first-minute` legitimer Atemabtrag und Konto/Feld/Hint/Retikel vor Kauf |
| `hud/720p-purchase.png` | bestätigter normaler oder hostgebuchter Kauf; Shop-HUD verschwunden, anschließende echte Rückkehr |
| `hud/720p-scanner.png` | existierende `volume:scanner` / `scanner:host` tatsächliche freigeschaltete gültige Tiefenprobe; keine abgeschnittenen Layer |
| `hud/720p-vehicle.png` | vorhandene echte `volume:machines` oder `vehicles:...` Fahrt, tatsächlich bestätigte Energie/Speed/Modus |
| `hud/720p-context.png` und `hud/3440x1440-context.png` | nachweislich echte Zustände in Map/Pause/Photo, UI-Skala max 1,3; Foto ohne HUD, Glütchen/Fokus weiterhin getrennt; scharfes Papier, keine Randüberdeckung |
| `hud/rejoin.png` | vorhandene echte Host/Gast/Rejoin-Route, Konto/Scanner/Inventar/Notice aus neu bestätigtem Zustand |

Die vorherigen Core-/Doti-Belege beweisen die Herkunft und Fachregeln, **nicht** das Rendering des neuen produktiven Skins. Vor Abschluss echte Bildsichtung (Papier/Tinte auch im hellen Eis, alle Labels, Icons, Balken/Marke und Pixelzentrierung) und CPU-Bericht nachtragen, keine GPU-Performance-Wiederholung nur für diese Darstellungsänderung. E191 als Gesamtticket bleibt beim zentralen Owner.

### Reale Teilprobe a494da9
Einzelner isolierter 720p-Run art:rim B, Exit 0, frame 900, 360.152527 m3
echter Abtrag, Ziel 33/SCAN1, Wasser 0.809m, 17705.39 Teamkasse und aktives
Cozy-HUD. Bild einzeln angesehen: klarer Aufbau/mobile Dock, kleine
Sekundärlabels und enge Hint-Zeilen gezielt nacharbeiten. [Original und
Szenenreceipt](../review/e226/a494da9/README.md). Kein Voll-HUD-Abschluss.
