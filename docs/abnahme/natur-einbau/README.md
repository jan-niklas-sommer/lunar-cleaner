# Neue Naturmodelle im Waldplaneten

Die 44 Modelle aus [art/claude-cozy/nature](../../../art/claude-cozy/nature/README.md) ersetzen die Originale aus `art/vegetation` in der lokalen Spielprobe und in der Kugelprobe. Der Auftraggeber hat den Einbau am 28.12.2026 beauftragt. Das löst die Vorgabe aus E247, Iteration 3, ab. Die Originaldateien bleiben unverändert im Repository.

## Was sich geändert hat

- **Paket:** `tools/forest_preview_assets.py` legt die Modelle unverändert unter `forest/claude/nature/` ab, die Texturverweise lösen dort auf. Die 132 alten Dateien liegen noch ungenutzt im Paket. Das Paketwerkzeug und die Materialprüfung sind gerade für E263 und E259 reserviert. Die Umstellung beider Werkzeuge liegt fertig auf dem Branch `feature/nature-paket`.
- **Detailstufen:** [preview_nature_lod.rs](../../../src/forest_planet/preview_nature_lod.rs) wählt sie nach Kameraabstand statt fest beim Platzieren. Bäume zeigen LOD0 bis 15 m und LOD1 bis 42 m, kleine Pflanzen bis 8 m und 24 m. Die neue Stufe lädt unsichtbar und wird erst fertig eingefärbt getauscht. Standorte, Kollision und Zufallsfolge sind unverändert. Die Kugelprobe wechselt bei 16 m und 45 m (vorher 25 m und 65 m).
- **Schnee:** Jede Stufe bekommt Kappen auf ihren eigenen Blättern. Dazu legt `local_frost.wesl` einen feinen Belag auf alles, was nach oben zeigt. Beides schmilzt über dieselbe Maske.
- **Eiszapfen:** neue Ansatzpunkte aus dem Manifest der Modelle.

## Geprüft

Seed 42, RTX 2070 SUPER, 1920 × 1080, `dev`-Profil. [Vorher und nachher bei gleicher Kamera](vorher-nachher.jpg), links alt, rechts neu. [Nahsicht](nahsicht.jpg): Kiefer verschneit und aufgetaut, Birke, toter Baum, Busch, Kugelprobe. Kameras in [route.txt](route.txt) und [nah.txt](nah.txt), Start wie in der [Materialprüfung](../material-review/README.md).

Im ersten Durchlauf stammten die Kappen aller Stufen aus LOD2 und schwebten nah als weiße Platten über den Zweigen. Deshalb folgen sie jetzt der sichtbaren Stufe.

Tests nach dem Zusammenführen mit `main`: 116 in der lokalen Spielprobe und 52 in der Kugelprobe bestanden, darunter neue für Stufenwahl, Schneetausch neben aufgetauten Nachbarn und verdeckte Flächen.

## Leistung

Je zwei Läufe alt und neu im Wechsel, Median in ms.

| Blick | GPU alt | GPU neu | Bildzeit alt | Bildzeit neu |
|---|---|---|---|---|
| Weg | 13,1 / 10,1 | 8,9 / 10,6 | 47,6 / 45,5 | 38,1 / 47,9 |
| Wald | 14,6 / 12,7 | 10,0 / 11,4 | 56,0 / 55,6 | 42,2 / 56,0 |
| Gang durch den Wald | 13,4 / 12,6 | 9,2 / 10,5 | 48,1 / 56,4 | 40,7 / 52,0 |
| Dorf | 7,5 / 8,6 | 6,9 / 7,6 | 31,5 / 37,8 | 30,2 / 41,0 |
| Überblick | 12,6 / 14,4 | 10,1 / 11,3 | 49,1 / 58,6 | 44,5 / 60,9 |
| Ufer | 4,7 / 5,1 | 4,8 / 5,5 | 17,4 / 22,4 | 20,9 / 34,4 |

Auf dem Rechner liefen gleichzeitig fremde Builds. Die Bildzeit schwankt dadurch stark und erlaubt kein Urteil über kleine Unterschiede. Die GPU-Zeit liegt in den Waldszenen überwiegend niedriger, am Ufer etwas höher. Beide Stände verfehlen 60 FPS deutlich, das bleibt Aufgabe von E256.

## Offen

Wind in Kronen und Gras (E255), Messung auf ruhigem Rechner und im Release-Profil (E256), Koop mit zwei Rechnern. Die Kugelprobe zeigt die Pflanzen weiterhin ohne Schnee. Playtest-Feedback ausstehend.
