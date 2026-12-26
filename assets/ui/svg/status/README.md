# E147 – Stationssymbole

Eigenständige Vektorzeichnungen entlang des [gemeinsamen SVG-Vertrags](../../../../docs/svg-stil.md). Keine übernommenen Pfade oder Fremdtexturen. Form, Innenraum und Kontur tragen die Aussage auch ohne Farbe: acht Eissorten unterscheiden sich durch Kristallspitzen, Schichten, Risse, Kubatur, Strömungslinien oder fremdartigen Kern. Blizzard hat Schneepunkte und Bewegungsspuren, Eisregen kantige Tropfen; Warnung bleibt Dreieck und Ausrufezeichen.

## Stabile IDs

`src/ui/status_icons.rs::StatusIcon` bildet die folgenden IDs auf native Bevy-/Lunex-ImageNodes ab. Es gibt keine zweite Namens- oder Übersetzungstabelle im HUD.

| Familie | IDs | Aktuelle Nutzung |
| --- | --- | --- |
| Navigation | `nav-homebase`, `nav-map`, `nav-shop`, `nav-statistics` | echter Homebase-Knopf, Karten-/Zielfelddarstellung, Werkzeugpreis/Shop, Fortschrittsanzeige |
| Ressourcen | `resource-money`, `resource-gas`, `resource-plasma`, `resource-power` | echtes Teamkonto, Gasfeldlegende und Tank-/Akku-Info; Plasma-Ressourcenmarke vorbereitet, kein erfundener separater Vorrat |
| Material | `ice-snow`, `ice-normal`, `ice-glacier`, `ice-blue`, `ice-black`, `ice-crystal`, `ice-ancient`, `ice-alien` | Vorschau/Zuordnung für E93/E106; keine vorgetäuschten Schichtwerte in einem bestehenden Spiel |
| Wetter | `weather-clear`, `weather-blizzard`, `weather-fog`, `weather-freezing-rain`, `weather-thunderstorm` | Vorschau/Zuordnung für E127 |
| Warnung | `warning` | eigenständige Form für die spätere Meldungsintegration |

Je Motiv vier Varianten: ohne Suffix farbig für dunkle UI, `-light` farbig für hellen Grund, `-ink` einfarbig Nacht für hellen Grund, `-snow` einfarbig Schneeweiß für dunklen Grund. Monovarianten sind echte Einfarbzeichnungen mit transparenten Aussparungen, keine bloß entsättigten Farbversionen. Beschriftungen bleiben native deutsche Texte; ein Icon ersetzt nie seine Semantik. Gas und Homebase behalten ihre bisherigen 3D-Kartenmarken und zugehörigen Legendefarben.

E93 ist auf dem parallelen Hauptstand inzwischen definiert (`balancing::strata::MaterialId`). Der öffentliche Adapter `crate::ui::status_icons::for_material_key(material.key())` ordnet exakt `schnee`, `eis`, `gletschereis`, `blaueis`, `schwarzeis`, `kristalleis`, `uralt_eis`, `alien_eis` auf die acht obigen IDs zu. Unbekannte IDs ergeben `None`, niemals stillschweigend normales Eis. E106 kann diesen Adapter beim tatsächlichen Materialsample verwenden; die Vorlage zeigt weiterhin keine erfundenen Daten.

## Bearbeitung und Export

Die SVG-Dateien sind einzeln editierbare kanonische Quellen. Optional generiert `python tools/make_status_icons.py --output assets/ui/svg/status` die ursprüngliche geometrische Set-Fassung; bewusst nicht blind nach einer manuellen SVG-Überarbeitung ausführen. E145s `python tools/svg_export.py --family status` rendert die aktuellen Quellen in 16, 24, 48, 96 px.

- 22 Motive, 88 SVG-Master, 352 Rasterdateien.
- `python tools/svg_export.py --family status --check` bestätigt reproduzierbare PNG-Bytes; 461.173 Byte PNG, 4.347.904 Byte reine unkomprimierte RGBA8-Pixelnutzlast über alle Größen/Varianten. Bevy lädt verwendete Tier-Pfade bedarfsweise.
- Kontaktbögen [Navigation/Ressourcen](../../../../docs/abnahme/e147/contact-1.png), [Eissorten](../../../../docs/abnahme/e147/contact-2.png), [Wetter/Warnung](../../../../docs/abnahme/e147/contact-3.png). Echte Raster bei 16/24/48/96 px auf hell/dunkel, nachgesichtet und überarbeitet. Bei 16 px bleiben Unterschiede durch Form und benachbarte Beschriftungen; für textlose Materialidentifikation 24+ px bevorzugen.
- Der Export wurde auf korrekte Dimension, gültigen transparenten Außenrand in sämtlichen Tier-PNGs und die zwei exakt einfarbigen Monopaletten geprüft.

`EISPLANET_REVIEW_STATUS_CATALOG=1` (nur in einem expliziten `EISPLANET_REVIEW_PNG`-Spielstart) zeigt alle 22 Motive mit dem Hinweis „Keine Livewerte“. `..._NOICONS=1` ermöglicht native A/B-Vergleiche mit demselben Save und `..._DARK=1` schaltet ausschließlich zum visuellen Test Sonnenstärke und Umgebungslicht herunter. Diese Funktionen sind keine Wetter-/Scanner-Simulation oder reguläre Bedienoption.
