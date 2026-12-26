# E92 – Freie Natur und Eis

## Bibliothek / Zuständigkeiten

16 individuelle GLBs, alle in Metern, +Y oben, lokaler Nullpunkt `Ground`
(Scene 0). Assetpfade relativ zu `assets/`. Die Wurzeln/Felsen sitzen bewusst
teilweise unter y=0, damit keine sichtbare Spalte entstehen. Der konservative
Radius im Manifest umfasst die gesamte Silhouette (nicht nur Stammdicke).
`kind`, `family` und `key` sind stabile visuelle Identitäten. E104/E107
besitzen Platzierung, Abstände/Regrowth und Biome; dieses Paket ändert keine
Simulation. Registry und Platzierungs-LOD werden nicht dupliziert.

| Familie | Varianten |
|---|---|
| conifer | pine_a, pine_b, pine_sapling, pine_sparse |
| birch | birch_a, birch_b |
| bush | bush_a, bush_flowering |
| grass | grass_a, grass_sparse, plant_flowering |
| moss | moss_patch_a (flache CC0-Grasvariation, kein botanisches Moos) |
| stone | stone_a, stone_b, stone_tall, stone_cluster |

Keine separaten, künstlich als LOD bezeichneten Modelle: pine_sparse und
grass_sparse sind eigene Formen. Das Manifest enthält die echten
Dreieckszahlen (58–4520). Spätere Instanzierung und Sichtweite muss E104
am Spiel messen.

## Quellen und Lizenz (CC0 1.0 Universal)

[Quaternius – Ultimate Stylized Nature](https://quaternius.com/packs/ultimatestylizednature.html)
(Mai 2022), [Autorenpaket auf Poly Pizza](https://poly.pizza/bundle/Ultimate-Stylized-Nature-Pack-zyIyYd9yGr)
(Juli 2022); fünf exakte Gruppen-GLBs. Die Modellseiten und der Autor
weisen CC0 aus. Die ursprüngliche Google-Drive-Lizenzdatei wurde wegen
Downloadquote nicht separat gelesen; maßgeblich sind der veröffentlichte
CC0-Hinweis und die identifizierten Autorenpakete. Kein MegaKit benötigt.

[ambientCG Ice 002](https://ambientcg.com/view?id=Ice002) (2018-09-05),
[CC0-Lizenzhinweis](https://docs.ambientcg.com/license/). Verwendet:
1K-PNG Color, NormalGL, Roughness (kein Displacement und kein NormalDX).
[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/).

`manifest.toml` dokumentiert je Quelldatei den exakten Download, die
Detailseite, Autor, CC0-Beleg, Original-SHA256 und Bytezahl. Pro Modell
Quellgruppe und Quellknoten, abgeleiteter SHA256; pro einzelner
Textur Quellmitglied, originaler und abgeleiteter SHA256. Eigene
Konvertierungen/Anpassungen dieser CC0-Assets ebenfalls CC0. Die
Originalgruppe wird nicht als doppelter Assetbestand eingecheckt.

## Import / technische Entscheidungen

`python tools/nature/import_nature.py --sources <Ordner-der-Originaldateien>`
mit Python 3.14+; Originalnamen und SHA256 im Manifest. Der Import ist
offline reproduzierbar und schlägt bei nicht exakt passenden Originalen fehl.
Er backt Maßstab und Rotation jedes Quellknotens in die Meshkoordinaten,
entfernt die Anordnungstranslation, transformiert Normalen invers und
berechnet bei den Bark-Normalmaps orthogonale Tangenten. Matte, nichtmetallische Materialien passen zur Bildsprache. Die gemessenen
CC0-Farbatlanten für Kiefer, Birke und Busch sind bewusst in kühles,
entsättigtes Grün umgefärbt (Luminanzstruktur und Alpha erhalten).
Blätter/Blüten: beidseitige Alpha-Masken (Cutoff 0,45) statt transparenter
Sortierflächen. Grass-Small wird für die Moos-Variante aus sechzehn
flacheren, ungleich verteilten Büscheln zusammengesetzt.

Produktionspipeline: sRGB-Farbmaps, lineare Normal-/Roughnessmaps,
vollständige RGBA8-KTX2-Mipketten (Zstandard verlustfrei je Stufe);
sRGB korrekt, Alpha premultipliziert gefiltert, Coverage je Mip
an Cutoff angenähert; Normalen neu normalisiert. Kein BasisU-Claim.
Externe KTX2-URIs sind **Bevy-spezifisch** (pinned 0.20.1), nicht
portables Standard-glTF. Für Standardviewer gibt der gleiche Importer
mit `--portable --output <anderer Ordner>` dieselbe Geometrie und PNGs
aus, ohne zweite Texturbibliothek in den Spielassets. Bevy-GLTF-Loader
liest die externe URI per Dateiendung und verwendet die passenden
linear/sRGB-Einstellungen. Tatsächlicher Bevy-Import/GPU-Render bestanden: [E92-Abnahme](../../docs/review/e92/README.md).

10 geteilte Naturtexturen + 3 Ice002-Maps (keine Textur dupliziert zwischen
Varianten). Texture-memory theoretisch 34.952.516 RGBA8 Bytes inkl.
aller Mips (~33,3 MiB), nicht gesamter GPU-Verbrauch. Skalierung 512/1024 px.
Ice002: Albedo auf blaugrauen #789CB8-Grundton mit ursprünglicher
Luminanzstruktur abgestimmt, NormalGL linear (16→8 Bit),
Roughness in G (R=255, B=0) der metallic/roughness-Map.

## Prüfung

`python tools/nature/validate_nature.py` prüft tatsächliche
Meshdaten, Checksummen, Anker, Meterbounds, Dreieckszahlen, Normalen,
Tangenten, alle relativen Bildreferenzen, Alpha/Mip-Coverage, vollständige
Dekompression jeder KTX2-Mipstufe und bytegenauen Texture-Memory.
Bei sehr kleinen Mips sind diskrete Coverage-Sprünge unvermeidbar
(1×1 unter Cutoff); mittlere Mips bleiben sehr nah an der Vorlage.
GPU-Test und Sichtprüfung für die tatsächliche Bevy-Importpipeline:
`cargo run --offline --example nature_showcase -- <neuer absoluter Präfix>`.
Vier offscreen Bilder (Übersicht/Detail × Sonne/Schatten); alle Modelle,
unverändertes Handschuhmodell, 1-m-Lineal, Ice002 mit 1-m-UV-Wiederholung.
Der Test gibt für alle 13 Texturen die tatsächlichen Image-Deskriptoren
und Mip-/Memory-Werte aus und verdunkelt dieselbe Szene mit einem echten
Schattenwerfer. Kein Spielfenster, kein Save, kein Audio.

## E107 regionale Erweiterung (original CC0)

Sieben eigene, untexturierte stilisierte Formen, ergänzt im selben
`manifest.toml`: `fungus_spire`, `fungus_canopy` (geschwungene sich
verjüngende Stiele, gewölbte Hüte mit Unterseite und Lamellen), `fungus_cluster`
(kleinere Bodengruppe), `basalt_spire`, `basalt_cluster` (dunkle gebrochene
Basaltsäulen), `dry_tuft` (strohiges trockenes Gras) und `coastal_reed` (kühles
Ufergras). Alle +Y, Metermaß, Ground-Anker, exakte Silhouettenradien und
Quell-/Asset-Hashes. Keine fremden Vorlagen, keine neuen Texturpuffer.
Generator `python -B tools/nature/biome_models.py` reproduziert die
originalen GLBs und die eigene markierte Manifestsektion; voller E92-Import
ruft denselben Generator am Ende auf. Validiert mit 23 Modellen.
Originalmodelle separat in Bevy:
`cargo run --offline --example nature_showcase -- <neuer Präfix> biomes`.
