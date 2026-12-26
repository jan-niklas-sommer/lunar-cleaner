# Stationsmarken · Gestaltung und Einbau

**Warum diese Formen?** Auf dem Eis muss man erst die Silhouette lesen und dann den hübschen kleinen Mechanismus entdecken können. Der Kristall hat sechs selbst aus der Ferne erkennbare Äste; die Spitze des Brenners zeigt in Arbeitsrichtung; der kugelige Heizhelfer hat einen Tragegriff, einen geschützten warmen Kern und übergroße Fäustlinge. Kein Eis-Symbol als allgemeines Ersatzzeichen und keine Fassung um jedes Icon.

## Zeichenvertrag

| Element | Werkstattregel |
| --- | --- |
| Master | Quadratische SVG, `viewBox="0 0 48 48"`. Optische Mitte (24,24), Richtungs- oder Gewichtsausgleich bis ca. 2 Einheiten. Kernform i. d. R. 4–44; schlanke Spitzen oder seitliche Handschuhe dürfen optisch überragen. Keine unsichtbaren Elemente als künstliche Bounds. |
| Kontur | Dunkle, runde Außenlinie 2.5–3 Einheiten; kleine gefüllte Bauteile dürfen auf einen zusätzlichen Strich verzichten. Gelenke, Griffe, Achsen und Ventile anschließen, keine schwebenden Zierringe. |
| Innenraum | Wichtige Aussparung mindestens 3–4 Einheiten. Die Figur muss als Schwarzsilhouette und ohne Farbe funktionieren. Bei 16 px Details weglassen oder verbreitern: eigene Quelle in `optical16/<id>.svg`, kein pauschales Nachschärfen. |
| Licht | Schneeweiß oben/links; Stahlkante unten/rechts. Eine Fläche pro Materialwechsel genügt. Wärme sitzt am Funktionsort (Ventil, Kern, Flamme), nicht als überall verteilte Konfetti. |
| Interaktion | Label, Fokusrahmen, Hitbox, Tab-Reihenfolge und Screenreader-Semantik bleiben am Button. Das Bild ist `Pickable::IGNORE`; es ersetzt nie die Zustandsanzeige. Ruhig: bestehende Oberfläche. Hover: Eislinie; Fokus: warmer Rand, auf Primärknopf heller Rand; gedrückt: sichtbare Verdichtung, Bewegung nur ohne Bewegungsreduktion. Disabled: gedämpfte Fläche/Text und deaktivierter Button. Gefahr braucht eigene Form + Text, nicht nur Rot. |

**Palette (sRGB)**: Nacht `#102737` für Kontur/Visier, Stahl `#396478` für versenkte Flächen, Eis `#76D8EB`, Schneelicht `#EAF7FA`, Arbeitswärme `#FFB45F`, Warnkoralle `#FF917B`. Stahl darf für beleuchtetes Metall aufgehellt werden. Der Kontrast der Oberfläche darf nicht vom Farbton allein abhängen. Neutrale oder einfarbige Varianten als eigene IDs; nicht auf einen Graufilter für Warnungen verlassen.

## Dateien und Export

Eine Quelle je Motiv: `assets/ui/svg/<family>/<id>.svg`. Keine laufzeitabhängigen Website-Schriften, Netzwerkressourcen oder eingebetteten Bitmaps. Keine doppelte kanonische Baumstruktur. Die generierten RGBA-PNGs heißen `<family>/raster/<id>-{16,24,48,96}.png`. Der Export sortiert die IDs und lädt keine Systemfonts. Beide Exportdurchgänge müssen dieselben Bytes liefern. Daten für Zustandsanimationen können neben dem Master liegen, ohne die exportierbaren Master-IDs umzubenennen.

```sh
# Nur im Autorentool-venv, keine Spielabhängigkeit
python -m pip install resvg-py==0.6.0
python tools/svg_export.py --family foundation
python tools/svg_export.py --family foundation --check --expect rime pilot-torch kiln-bot
```

**Lunex:** `crate::menu::illustration::icon_node(family, key, logical_px)` in eine vorhandene Button-/HUD-Hierarchie einsetzen. Es muss eine exportierte ID geben; der AssetServer meldet fehlende Bilder. Die reale Bevy-Knotenbreite nach DPI/UI-Skalierung bestimmt die nächsthöhere Bildstufe (maximal 96). Das Bild macht keine Eingaben und ändert keinen Weltzustand. Normale Integration: Kristall am Solo-/Fortsetzen-Knopf, Brenner am Werkzeugreiter und Kesselhelfer am Automatisierungsreiter. Kein Laden aller Größen im Voraus; mehrfach verwendete Pfade teilen Bevy-Handles.

## Werkzeugentscheidung

Prüfstand: Spiel **Bevy 0.20.1**, bevy_lunex 0.8.0 auf `15fdc85`. Primärquellen am 26.12.2026 abgeglichen:

| Kandidat | Kompatibilität, Lizenz und Konsequenz |
| --- | --- |
| [Vello](https://github.com/linebender/vello) mit [bevy_vello](https://github.com/linebender/bevy_vello#bevy-version-support) | MIT oder Apache-2.0; `bevy_vello 0.15.0` deklariert [Bevy ^0.20.0](https://crates.io/api/v1/crates/bevy_vello/0.15.0/dependencies), Vello 0.12. Echter UI-/Welt-Vektorpfad, interessant für kontinuierliche Vergrößerung. Zusätzlicher GPU-Compute-/Kompositionspfad und optionales SVG-Feature. Die begrenzten, vorab bekannten UI-Größen brauchen das hier nicht. |
| [bevy_svg](https://github.com/Weasy666/bevy_svg) | MIT oder Apache-2.0; 0.20.0 deklarierte [Bevy ^0.20](https://crates.io/api/v1/crates/bevy_svg/0.20.0/dependencies). Vektorgrafik als Geometrie; geeignet für Weltobjekte, keine unmittelbare Verbesserung gegenüber einem ImageNode im bestehenden Clipping/Fokus-Layout. Vor Import eigener komplexerer SVGs separat prüfen. |
| Vorgerasterte Originale | `resvg-py==0.6.0`, unverändertes Cargo.toml/Lockfile, normale PNG-Ladepipeline. Bei 200% UI-Skalierung wird z. B. aus 24 logisch die echte 48er Quelle. Keine Runtime-SVG-Tessellierung. Sehr große kontinuierliche Zooms über 96 px wären ein anderer Anwendungsfall; keine Performance-Behauptung über **nicht** eingebaute Alternativrenderer. |

Die drei Beispielgrafiken sind keine umgefärbten Stockicons. [Lucide](https://lucide.dev/license) (ISC, bestimmte Feather-Anteile MIT), [Tabler](https://github.com/tabler/tabler-icons/blob/main/LICENSE) (MIT) und [Game Icons](https://game-icons.net/about.html) (überwiegend CC BY 3.0; einzelne Quelle/Credits verpflichtend) wurden erwogen, nicht importiert. [Bevypunk](https://github.com/IDEDARY/Bevypunk#licensing) ist eine Referenz für lesbare Fokuswechsel und gestaffelte Gestaltung, kein Assetvorrat. Code MIT/Apache-2.0, Projektkunst demo-only und Drittinhalte mit eigenen Rechten. Keine Gestaltung kopiert. Siehe [Herkunft](../assets/ui/svg/foundation/CREDITS.md).

## Sicht- und Speicherprobe

Den [Größenvergleich](abnahme/e145/masters-native.png) bei 100 % ansehen. Das erste Muster hatte zu kurze Kristalläste und am kleinen Brenner eine untergehende Ventilgruppe. Die finalen Formen haben längere freistehende Äste, eine hellere, gerichtete Düse und dedizierte 16er-Zeichnungen ohne Kleinteile. Das Blatt ist eine Rasterquellenprüfung, **kein** Ingame-Beleg.

Die zwölf exportierten Originale belegen **27.912 Byte PNG**. Pro Motiv und Auflösung ergibt der unkomprimierte RGBA8-Pixelinhalt 1.024 / 2.304 / 9.216 / 36.864 Byte. Alle vier Größen eines Motivs zusammen: **49.408 Byte**, alle zwölf zusammen **148.224 Byte** (144,75 KiB). Das ist Pixelnutzlast ohne Allocator, Treiberpadding oder temporäre Kopien; nicht als GPU-Gesamtverbrauch ausgeben. Im normalen Startmenü wird nur der benutzte Pfad angefordert, bei 24 physischen Pixeln 2.304 Bytes Nutzlast.

Für den echten Buttonvergleich mit der Produktions-EXE `EISPLANET_REVIEW_PNG`, `EISPLANET_REVIEW_SIZE=1280x720` und `EISPLANET_REVIEW_ICON_PX=16|24|48|96` setzen (pro Lauf genau eine Zahl und einen neuen PNG-Pfad). Diese isolierte Prüfoption zeigt die drei Marken zum A/B-Vergleich nebeneinander am echten Solo-Knopf; außerhalb der Prüfung behält jede Schaltfläche ihre normale Bedeutung. `E145_ICON_READY` meldet vom Plugin-Aufbau bis zu den drei vorhandenen, ausgelegten Texturen mit realen Pixelmaßen; kein synthetischer GPU-Zeitstempel. Für das tatsächliche Menü ohne Prüfgröße laufen lassen. Die [native Abnahme mit Messdaten und Vorher/Nachher](abnahme/E145.md) dokumentiert die Laufzeitgrenzen und die reale Pixelprüfung.
