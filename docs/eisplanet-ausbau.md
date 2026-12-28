# Unter dem Eis · Technik und Spielregeln für E91–E112

> **Bindende Entscheidung 28.12.2026:** Der volumetrische/Voxel-Ausbau ist pausiert; neue Entwicklung folgt [Waldplanet-E241–E250](waldplanet.md). Feste Erd-Hügel, dünne einheitliche Schneedecke, sichtbare Wälder/Wege/Dörfer und flächiges Auftauen. Alte Regeln gelten nur für die unveränderte Legacy-Volume-Welt; keine Fortsetzung alter Voxel-Tickets ohne neue ausdrückliche Freigabe. Erstes neues Entwicklungsziel E247.

Planungsstand auf Basis von 9f55341. Die laufende Qualitätsrunde bleibt unabhängig. Die folgenden Entscheidungen sind Vorschläge für den ersten Playtest. Keine Bibliothek wurde bislang ins Spiel eingebaut oder darin gemessen.

## Was wir übernehmen

| Quelle | Einsatz und Grenze |
| --- | --- |
| [bevy-planet-engine 0.1.1](https://docs.rs/bevy-planet-engine/0.1.1/bevy_planet_engine/) · [MIT und Beispiele](https://github.com/dmoore-dwmmholdings/bevy-planet-engine) | Erste Wahl für Seed, Relief und Küsten. World und SurfaceSampler zunächst ohne PlanetPlugin verwenden. So behalten wir PlanetGrid, Hex-IDs und Schmelzspuren. LOD, Wasser und Atmosphäre separat bewerten. [Veröffentlichte Abhängigkeiten](https://crates.io/api/v1/crates/bevy-planet-engine/0.1.1/dependencies) verlangen Bevy ^0.20.1. Der ursprüngliche Pin =0.20.0 passte nicht. E91 Schritt 1 hebt Bevy separat auf =0.20.1; die Bibliothek selbst wird erst in Schritt 2 erprobt, nach echtem Build und Messung. |
| [FastNoise Lite 1.1.1 für Rust](https://docs.rs/fastnoise-lite/1.1.1/fastnoise_lite/) · [MIT](https://github.com/Auburn/FastNoiseLite/blob/master/LICENSE) | 3D-Noise und Domain Warp für Adern, Schichtstärke und Feuchte. Bei Problemen mit der Planet-Engine auch Relief damit auf dem vorhandenen Kugelraster erzeugen. Kein zweiter kompletter Renderer. |
| [bevy_terrain](https://github.com/kurtkuehnert/bevy_terrain) · [Manifest](https://github.com/kurtkuehnert/bevy_terrain/blob/main/Cargo.toml) | Sphärisches LOD als technische Referenz. Das geprüfte Manifest nennt Bevy 0.14. Code MIT oder Apache-2.0, Beispieldatensätze ausgenommen. Kein Direktimport. |
| [Quaternius Ultimate Stylized Nature](https://quaternius.com/packs/ultimatestylizednature.html) | Hauptpaket für Vegetation und Landschaft. CC0, glTF, nahtlose Texturen und Normalmaps. Einen zusammenpassenden Satz auswählen und im Spiel prüfen. |
| [Quaternius Stylized Nature MegaKit](https://quaternius.com/packs/stylizednaturemegakit.html) | Ergänzungen nur aus dem tatsächlich kostenlosen CC0-Download. Der Gesamtkatalog enthält kostenpflichtige Varianten. Keine Fremdengine-Shader voraussetzen. |
| [ambientCG Ice 002](https://ambientcg.com/view?id=Ice002) · [CC0](https://docs.ambientcg.com/license/) | Mikrostruktur für Eis ausprobieren. Relief und Kontrast an die stilisierte Natur angleichen. Schimmer, Tiefenfarbe und sichtbare Schichtgrenzen im bestehenden Planetenshader gestalten. |

Quellen, konkrete Version, Prüfsumme, Bearbeitung und Lizenz pro übernommenem Paket festhalten. MIT-Hinweise mitliefern. Keine externen Downloads beim Spielstart. Fehlt ein optionales Paket, mit dem geprüften Grundpaket weiterarbeiten.

## Gemeinsamer Vertrag

- Weltprofil aus Seed, Generatorversion, Radius, Raster und eingefrorenen Erzeugungswerten speichern. Alle Entwurfswerte aus assets/balancing.toml lesen. Zwei getrennte Seeds für Gelände und Dekoration aus dem Weltseed ableiten. Die Wahl der Kamera ändert weder Gelände noch Gewinn.
- Richtung auf der Einheitskugel in stabile Weltkoordinaten umrechnen. Gemeinsame Oberflächenabfrage liefert Bodenradius, verbleibende Schichten, Außenradius, Normale und Biom. Die bestehende Referenzfläche im Hex bleibt Grundlage für die Bilanz. Spielvolumen je Säule = zugeordnete Referenzfläche × entfernte radiale Dicke. Diese bewusst vereinfachte Näherung bleibt unabhängig von Dreiecken und Sichtweite.
- Eine zusammenhängende Säule pro Position, Abtrag von oben nach unten. Gräben, steile Wände und tiefe Löcher sind möglich. Frei unterhöhlte Decken und echte Höhlen wären ein eigenes Volumenmodell. Bruchstücke bleiben vorerst reine Effekte. Bewuchs erst nach Freilegung aktivieren.
- Bei E90 ergeben 50,27 km² × 1.600 Zellen/m² rund 80 Milliarden Zellen. Keine globale Tiefenmatrix. Unberührte Schichten reproduzierbar erzeugen, geänderte Bereiche adaptiv speichern. Für Feldsummen eine feste, von Kamera und Hardware unabhängige Integrationsregel wählen. Verfeinerung erhält Volumen und Materialanteile.
- Der Host berechnet pro Treffer verbrauchte Wärme, tatsächliche m³ je Sorte und Restvolumen. An der Schichtgrenze nur verbleibende Energie weiterreichen. Feldabschluss bei 98 % entfernt ausschließlich den lokalen Rest. Vorschlag gegen Bonusmissbrauch: Automatikreste separat buchen und höchstens zum Basistarif vergüten, wenn Restzahlung aktiv ist. Bonus einmalig wie bisher. Keine Sackgassen durch unzugängliche Materialien.
- Neue Welten nutzen Volumen. Alte Spielstände bleiben im bisherigen Flächenmodus spielbar. Keine rückwirkenden Auszahlungen. Speichern und Netzwerk verwenden versionierte Daten. Spieler dürfen jederzeit erkennen, welcher Modus gilt.

## Zielszene

Vom Hangartor sieht man eine bläulich schimmernde Schneewehe. Der Atem legt eine dunklere Schicht frei. Ein Brenner öffnet einen Graben, in dessen Wand eine Kristallader glänzt. Der Partner scannt die Ader und wechselt das Werkzeug. Im freigelegten Grund erscheinen Moos und erste Pflanzen. Aus dem Jetpack bleiben Schneerand, Graben und neuer Wald gleichzeitig sichtbar. Diese Szene zuerst in E105 nachweisen, anschließend die Vielfalt ausbauen.
