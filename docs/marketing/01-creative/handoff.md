# An das Kernteam · Drehvorbereitung am 30.12.2026

**Bitte die folgenden zwei Compilerfehler und die Quellauswahl im jeweiligen Produktbereich prüfen.** Marketing hält die Produktpfade, Teamboards und Spielstände unverändert. Dieses Blatt ist die Übergabe aus dem eigenen Kampagnenverzeichnis. Der E250-Graph bekommt dadurch keine zusätzliche Abhängigkeit.

Der Prüfstand ist `546b4eb0593f4ee735841e65fee639b0b3eb05a2`, Rust 1.99.1 auf Windows, Bevy 0.20.1. Die unveränderte Arbeitskopie meldet bei `cargo build --locked --release --example forest_planet_global_play` zwei Fehler. Dieselben Fehler traten schon bei `0249b81a` auf.

| Ort | Befund |
| --- | --- |
| [Industrieszene](../../../examples/support/forest_session_industry_scene.rs#L1569) | E0061. Die Abfrage von IndustryModels verwendet die Entitätsmethode ohne Entity. Der Modellbestand ist eine Ressource. |
| [Bodenmaterial](../../../src/forest_planet/global_materials.rs#L280) | E0499. Die erste veränderbare Bildreferenz lebt beim Zugriff auf die zweite Textur in Zeile 287 noch. Die Lebenszeit der Habitatschreibphase begrenzen. |
| [Paketinventar](../../../tools/forest_preview_assets.py#L526) | Mit `--fieldbook --weather --owner-trees --gas-generator` fehlen an der Inventur zwei versionierte und gepinnte Quellen. Die zusätzliche Auswahl von `GENERATOR_ASSETS` in den Suchwurzeln eines separaten Leseprozesses liefert 779 Dateien. Der unveränderte Kandidatenprüfer meldet `assets_verified_only` für `normal-station-hd-tracks-gas-generator`. |

Für den getrennten Solar-Zweig ergeben sich 777 verifizierte Dateien. Der frühere unveränderte Build `0f85ff2c` kompiliert, enthält aber noch nicht den ganzen aktuellen Darstellungsstand. Er kann keinen Nachweis für neue Mechaniken oder die aktuelle Roboter- und Eisdarstellung ersetzen.

Marketing belegt bei Aufnahmen nur einen lokalen Grafiklauf zur Zeit. Vor jedem Fenster haben aktive Spielabnahme und bestehende GPU-Aufträge Vorrang. Ein gemeinsamer Host-/Gast-Dreh bildet eine zusammengehörige Sitzung. Keine öffentlichen Server, Produktions-Saves oder fremden Prozesse. Bei neuen Main-Übergaben werden betroffene Filmstellen erneut geprüft. Die Ergebnisse pro Profil stehen ab E311 im [Aufnahmepaket](../../../tickets/E311.md).
