# Eisplanet – Feldbuch-Art-Direction

Abgenommenes Referenzbild: Glütchens Feldbuch (27.12.2026). Der Auftraggeber bestätigt den handgemachten Cozy-Look ausdrücklich für UI/HUD. Das Spiel bleibt ein lebendiger Eisplanet, kein technisches Dashboard. Dunkle Stationstinte `#173D42`, Papier `#FFF1CF`, Apricot `#F5B272`, Mineralmint `#D5E8D9`, klare Silhouetten, handgezeichnet wirkende Konturen, subtile Materialdetails. Im laufenden Spiel muss der Bildschirm frei bleiben; die Buchmetapher eignet sich vor allem für Menüs. Keine eingefrorenen Texte in Rastergrafiken, echte Fokus-, Fehler-, Disabled- und Tastaturzustände, sprach- und skalierbare Runtime-Texte.

## Studio-Lieferung auf Main 267a1c5

| Paket | Beleg / Adapter | Stand |
| --- | --- | --- |
| Menü | [Feldbuch-Menüfamilie](menus/Feldbuch-Menuefamilie.jpg), [Schnittstelle](menus/README.md), `studio_cozy_menu` | Acht echte 720p-Lunex-Szenen; 3 CPU-Tests. Der finale Feuerzeug-Icon-Master wurde nach der Menü-Sichtprobe nochmals verbessert; keine Änderung am Layout. |
| HUD | [Feldtasche](hud/Feldtasche-Ueberblick.jpg), [Schnittstelle](hud/README.md), `studio_cozy_hud` | Vier echte 720p-Readbacks der finalen HUD-/Icon-Stände; 3 CPU-Tests. |
| Icons | [Zeichenatlas](icons/Zeichenatlas.jpg), [Vertrag](icons/README.md) | 22 Status-, 19 Ausrüstungs- und 5 Glütchen-IDs, 219 SVG-Quellen inkl. optischer Kleinmaster, 448 PNGs erneut bytegenau gerastert. |
| Tech/Common | [A/B](trims-tech/modelle-vergleich.jpg), [Vertrag](trims-tech/README.md) | 7 PBR-Karten, 5 Mip-Stufen, 3 echte unveränderte Original-GLBs als CPU-Lichtprobe. **Nur Vorschlag.** |
| Fahrzeuge | [A/B](trims-vehicles/Feldemaille-Fahrzeug-Vergleich.jpg), [Vertrag](trims-vehicles/README.md) | 3 PBR-Maps, 10 bestehende GLBs technisch geprüft. **Nur Vorschlag.** |
| Homebase | [A/B](trims-station/Station-Vergleich.jpg), [Vertrag](trims-station/README.md) | 6 PBR-Maps, vier emaillierte Schilder auf ursprünglicher Materialbühne. **Nur Vorschlag.** |

## Verantwortlichkeit und sichere Übernahme

- Claude besitzt Fahrzeug-, Werkzeug- und Gebäudemodelle sowie seine bestehende lokal entwickelte Art Direction. Die drei Trim-Familien sind **unverbindliche visuelle Referenzen**, nicht zur obligatorischen produktiven Übernahme und kein Auftrag, Claudes Modelle oder Materialien zu ersetzen. Der Auftraggeber betont die hohe Qualität der bereits lokal erarbeiteten Claude-Assets. Nichts daran überschreiben; auch dann keine Änderung, wenn Claude die Varianten vollständig ignoriert. Alte und neue Texturen/UVs bleiben separat.
- Das Kernteam registriert die UI-/HUD-Skins produktiv über die dokumentierten Adapter. Kein zweiter Ledger, keine zweiten Sitzungen, keine neue Zeit-/Wetterlogik, kein Ersatz der vorhandenen Core-Menüfunktionen. Host-Quittungen, Scanner-Gültigkeit, Epoch, Eingabe- und Fokusregeln bleiben maßgeblich. Produktionsansichten, echte Koop-Sitzung, lange Sprachen, Auflösungen und Steuerung separat mit minimalen notwendigen nativen Proben nachweisen. Die hier gerenderten Zustände sind Studio-Prüfdaten und keine behaupteten echten Spielfortschritte.
- Das Studio-Verzeichnis bleibt optional. `tools/e191_runtime_assets.json` enthält nur exakt wirklich benötigte Produktionsassets; keine breite `assets/studio/**`-Freigabe. Erst bei tatsächlicher UI-Integration die konkret verwendeten Runtime-Assets aufnehmen und Release-Verifikation anpassen. Falls Claude freiwillig eine Trim-Variante verwendet, bestehende Mip-/Materialregistrierung an kanonischen Pfaden erhalten oder explizit den alternativen Pfad unterstützen. Native Material-/LOD-Abnahme dann erst auf seinen echten Modellen.
- Keine von diesen Studien begründet eine erledigte produktive E191/E226-Abnahme. Kein neuer Gameplay-Auftrag, kein Core- oder Modellpfad geändert.
