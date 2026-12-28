# Waldflotte 5 · Ruhige Automatik und Dachschnee im UFO-Lichtkreis

**28. Dezember 2026** · Integration `fb9eab28`, Fahrzeugcode und gezielte Prüfungen `960adec9`. Der [vorherige Stand](Waldflotte4.md) koppelte den Bildausschnitt an die gesuchte Fläche. Dabei konnten Blickpunkt und Abstand mitten in der Fahrt springen. Das UFO bearbeitete ausschließlich die Bodenmaske.

## Steuerung

- Im Unimog und Hovercraft startet M die Automatik. Die Dachkanone wählt ihre Ziele selbst. Außenansicht und Cockpit bleiben bei der vom Fahrer gewählten Blickrichtung. Fahrzeug und Untergrund bestimmen weiterhin die normale Bewegung der Kamera.
- Ein weiteres M koppelt das Dachgerät wieder an den manuellen Rundumblick. Die linke Maustaste aktiviert die Wärme, V wechselt zur Zieloptik und C zentriert die Sicht. Die starre Frontöffnung arbeitet immer in Fahrtrichtung. X schaltet beide Geräte ab.
- Im UFO über die Dächer steigen und innerhalb der Arbeitshöhe von 24 m bleiben. M aktiviert den senkrechten Strahl. Im manuellen Modus löst die linke Maustaste aus. Auch seitlich erfasste Dachflächen können abschmelzen.

## Automatik

Die [Fahrkamera](../../src/forest_planet/fleet/drive.rs) verwendet in Auto und Aus dieselbe Berechnung. Die [Zielwahl](../../src/forest_planet/fleet/houses.rs) hält eine erreichbare Schneestelle in Weltkoordinaten, bevorzugt anschließend dasselbe Haus und prüft nach den Gebäuden zuerst die Spur voraus. Seitliche Suchsektoren beginnen an der aktuellen Kopfstellung. Die Suche läuft auch bei ruhendem Kopf. Bei verlorener Sicht bremst das Gerät ab.

Die [Drehbewegung](../../src/forest_planet/fleet/target.rs) verwendet eine kritisch gedämpfte Feder für beide Winkel und ein gemeinsames Geschwindigkeitslimit. Die [Flottenwerte](../../assets/balancing.toml) sind über `python -B tools/balancing.py --waldflotte` lesbar.

| Einstellung | Wert | Wirkung |
| --- | ---: | --- |
| `auto_slew_rad_s` | 1,05 rad/s | Höchstens rund 60° pro Sekunde, auch bei diagonalen Schwenks |
| `auto_smooth_s` | 0,30 s | Weicher Start und Auslauf |
| `auto_dwell_s` | 0,28 s | Kurze Pause nach der Bearbeitung einer Stelle |
| `auto_spray_deg` | 5° | Freigabe des Dachstrahls bei ausreichender Ausrichtung |
| `auto_scan_s` | 0,20 s | Regelmäßige Prüfung der Umgebung und des gehaltenen Ziels |

## UFO

Die [Suche](../../src/forest_planet/fleet/ufo_roofs.rs) prüft senkrechte Sichtlinien in der aktiven Gebäudeschale innerhalb des 40 m breiten Kreises. Ein Gebäude kann pro Puls höchstens einen Treffer erhalten. Der zentrale Strahl endet bei einem Dachkontakt auf dessen Höhe. Die [Effekte](../../src/forest_planet/fleet/art.rs) zeichnen eine Säule mit lokalem Licht, Dampf und Glut an bestätigten Treffern.

Der Bodenkontakt und die erreichbaren Gebäudeflächen teilen sich maximal 100 m² Wärmebudget je 0,1 s. Für Gebäudeschnee gilt dieselbe Objektmaske wie bei den Handgeräten. Nur eine bestätigte Differenz am Boden erhöht Fläche und Guthaben. Ein freigeräumtes Dach sperrt weiterhin die direkte Sichtlinie zum Boden.

## Technische Belege und Grenzen

[41 gezielte Rust-Prüfungen und 9 Python-Prüfungen](Waldflotte5/Logik.txt) bestanden auf Windows.

- [Kameravergleich](../../src/forest_planet/fleet/tests.rs) mit beiden Fahrzeugen, freier Suche und aktiver Zielbindung. Die Transformationen der Außenansicht und des Cockpits sind bei identischen Fahrzeug- und Eingabedaten in Auto und Aus gleich.
- [Bewegung](../../src/forest_planet/fleet/target.rs) bei 30, 60 und 144 Zeitschritten je Sekunde. Kontrolliert wurden Start, Abbremsen, Geschwindigkeitsgrenze, Zielverlust, Richtungswechsel und der kurze Übergang zwischen +179° und −179°.
- [Hütte aus Welt 42](../../src/forest_planet/fleet/houses_test.rs) mit originalem Dachschnee-Mesh, verdecktem und freiem Dach, erneutem Treffer, seitlichem Dach und Boden im selben Lichtkreis. Der Test prüft auch die gehaltene Zielposition während des Schwenks.
- Das Fahrzeugspiel verwendet das konfigurierte Raster mit 32.768 Zellen je Würfelseite. Ein gesonderter Versuch mit dem Fußgänger-Raster von 262.144 Zellen erreichte bei einem 40-m-Bodenpuls die Rechengrenze von `FrostSurface`. Dieses abweichende Raster ist für die UFO-Probe nicht freigegeben.

## Windows-Paket

Die Gesamtprobe fb9eab28 enthält den gemeinsamen Spieleinstieg mit Basis, Figur, HUD und allen fünf Fahrzeugen. Das Paket startet über **Gesamtprobe-Start.cmd** im freigeschalteten Probefahrtmodus. Der Build lief mit dem gesperrten Cargo-Abhängigkeitsstand und dem optimierten Entwicklungsprofil. Der SHA-256-Abgleich umfasst die Programmdatei und alle 661 Assetdateien. Der einzige Unterschied bei den Assets gegenüber 363e056c ist die Fahrzeugabstimmung.

| Datei | SHA-256 |
| --- | --- |
| forest_planet_global_play.exe | 4223795E4333E04EEA185E59BDA5BB0F3A4B23193A12E51C6052D59EEA3F0B34 |
| forest/asset-manifest.json | 215517C7A1E5631C5BB3DAC286F0802CC32FE75B192B1C8E2A4DF4CC5C5A91B2 |

**Offen** bleiben der visuelle Eindruck bei echter Fahrt und beim Überflug, die Tonprobe und der gemeinsame Wiedereinstieg auf zwei Rechnern. Es wurde kein zusätzliches Spielfenster gestartet. Playtest-Feedback ausstehend.
