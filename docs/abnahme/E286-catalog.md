# E286 – Dauerhaftes Asset-Testfeld: Katalog

`python tools/forest_testfield_catalog.py --stage <verified-runtime-assets> --out <testfield-catalog.json>` schreibt neben JSON auch das inhaltlich identische TOML (`testfield-catalog.toml`, optionale Frostdatei nur bei vorhandener Variante). Schema-Version 1, dynamischer, exakt im gelieferten Manifest nachgewiesener `asset_source_commit`. Das Skript benutzt **ausschließlich** die tatsächlich vorhandenen Manifest-Pfade und prüft jede Manifest-Datei auf Bytes und SHA256. Traversal-/Casefold-Duplikate, fehlende Dateien bzw. abweichende Hashwerte führen zu Abbruch. Alle 44 genehmigten Original-Vegetationsfamilien werden explizit aus `nature_families` ausgewählt; keine historischen Claude-Bäume, keine Doppel-LOD, keine Vorschau-/Vertragsduplikate. Neueste echte Winterfiguren/Handschuhe werden ausschließlich über produktive `models/player/`-Aliase ausgewählt.

## Layout

Asset-Maßstab 1, reale GLB-Szenenkoordinaten, keine geratenen Größen. Statische AABB aus tatsächlichen Positions-Accessorgrenzen und transformierten acht Eckpunkten, konservativ auch bei Rotation. Autorierte Skin-Bounds für stehende/sitzende Figuren, Handschuhe und weitere Skins aus tatsächlich gewichteten Vertexpositionen, Joint-Weltmatrizen und inversen Bind-Matrizen. Frost-Varianten werden als optionale Paarung am identischen Modellroot berücksichtigt, ihre räumliche Hülle geht in die gemeinsame Platzberechnung ein. Grundsätzliche Platzierung zentriert nach aktuellen X/Z-Maßen, mindestens ca. 4 m zwischen benachbarten Hüllen, 5 m Row-Aisles; prüft paarweise tatsächliche Hüllen auf Überlappung. Authored `Ground`-Marker richten Homebase-Rampe, Fahrzeug-Räder und stehende Figuren aus, unterirdische Fundamente heben sie nicht an. Sitzfiguren stehen auf tatsächlich ausgewerteter Pose; Werkzeuge und einzelne Handschuhe schweben frei in gut sichtbarer Höhe. Ruderboot steht im reservierten See und nicht auf dem Rasen. Keine zweite Pose/Gameplay-Autorität.

## Tatsächlicher generierter Nachweis

Manifest `E:\lunar-cleaner-playtests\Gesamtprobe-69bd575a\runtime-assets\forest\asset-manifest.json`, source `69bd575aa4a231e35d12ec08abc1640f1e6a7be3`. CLI Exit 0, `E286_CATALOG ... entries=129 frost_pairs=29 vegetation=44 zones=25 bounds=[-55.41,55.41,-20.0,303.583] exact_json_toml=true`. JSON- und TOML-Daten wurden erneut mit Standardparsern eingelesen und stimmen genau überein. Alle Einträge eindeutig und real aus dem Paket. 25 Sprungzonen auf freien Gängen; Spawn `[0,1.7,-10]`, Schneefeld bei X/Z `[-35,-5]`, See bei `[35,-5]`, Bootshülle[Position 34.99743, -0.20460, -4.85588], Homebase-Wurzely = 0. Die Fahrzeug-Wurzeln liegen ebenfalls exakt bei y=0.

| Gruppe | Anzahl |
| --- | ---: |
| Originale Vegetation (Nadelbäume, Laubbäume, Sträucher/Blumen, Bodendecker, Pilze, Steine/Totholz) | 44 |
| Dorf-Häuser/Nebengebäude | 8 |
| Dorf-Ausstattung inkl. Boot | 18 |
| Homebase | 1 |
| Hangar/Werkstatt | 6 |
| Roboter/Versorgung | 11 |
| Fahrzeuge | 5 |
| Winterfiguren/Sitzfiguren/Host- und Gast-Hände | 8 |
| Jetpack | 1 |
| Wärme-Werkzeuge | 13 |
| Tiere | 2 |
| Naturwunder | 5 |
| Entdeckungen | 7 |
| **Gesamt** | **129** |

- `E:\lc-testfield-catalog-69bd575a.json` SHA256 `527EF450D3FEAFA71F8C388899164F73738E3F838E7FD8B710FA62CB1BD9AD1F`
- `E:\lc-testfield-catalog-69bd575a.toml` SHA256 `1E95256D07D1BE7D2DC8EA41CC3BD19EF7CE09CB7577881C0CD4F8A3B353B15C`

Das Paketieren des endgültigen nativen Dauer-Testfelds läuft separat mit seinem eigenen manifestgenauen Stand, gleicher CLI und derselben Datenstruktur. Native visuelle/akustische Prüfung (insbesondere Frost, tatsächlicher Tool-Mix, Positionen, Animationen) bleibt eigene Abnahme. Keine GPU gestartet, Originale nicht verändert.
