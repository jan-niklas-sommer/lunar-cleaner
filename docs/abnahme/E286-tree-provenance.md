# E286 – tatsächliche Baum-Asset-Provenienz

Unabhängige nur-lesende Prüfung am 28.12.2026: Main `03597a02`, tatsächlich
gepackter Testfeld-Pfad `runtime-assets/forest/nature` aus Paket
`20261228-29db3667`. Alle **44/44 LOD0-GLBs besitzen 0 Texturen/Images**;
repräsentative SHA256s entsprechen bytegenau `art/vegetation`, nicht einem
neueren volumetrischen Asset. GLB-JSON-Accessor-/Primitive-Zählung:

| Original-Familie | Tatsächlicher E286 / art/vegetation Triangles, Texturen | art/claude-cozy/vegetation Triangles, Texturen | art/claude-cozy/nature Triangles, Texturen |
|---|---:|---:|---:|
| birch_a | 5.612, 0 | 5.612, 6 | 43.476, 3 |
| birch_b | 8.848, 0 | 8.848, 6 | 69.748, 3 |
| mountain_birch | 7.524, 0 | 7.524, 6 | 56.816, 3 |
| pine_a | 9.932, 0 | 9.932, 6 | 60.852, 6 |

SHA256 der `trees/birch_a_lod0.glb` Varianten:
- E286/Original: `579b7b61780ef9ca43b6c99c6404a39215e253bb157176da5ea7af57301dcde1`
- Claude Textur-Pass: `2338f59f38cebe4ed54b6a821d492811db4dc62ddc962fd6caa5f5358717a1a2`
- Claude Volumen-Pass: `68f7a72336415c5f49c511a484948baf1ab76b3752e0059b49e2a1ecfa51ef46`

Mac-Originale 4fd8dd5f (23:17 CET), 05aeb74f conifers (23:19 CET) und
Sammelfreigabe ba87e674 (28.12.09:10 CET) korrespondieren zu Galerie
`ee089a17`, SHA256 d928260cf37c4940f2f6e577eff46d4d0ea45bf50b0f235da386f5d59303e87f.
Tatsächliche alte Galerie `art/vegetation/review/evidence/gallery-desktop.png`
zeigt facettierte Kiefer A und 9.932 Dreiecke. Die jüngste volumetrische
Variante `art/claude-cozy/nature` wurde in 0f0f728d (28.12.18:23 CET)
explizit Co-Authored-By Claude Opus 5.6. `art/claude-cozy/nature/review/vergleich_baeume.jpg`
tatsächlich angesehen: links ursprüngliche flache/blättrige Kronen, rechts
runde dichte Volumen und Rindenrelief. Die Beschreibung des Eigentümers
passt zum rechten Bild, aber dessen Agentenprovenienz widerspricht seiner
Vorgabe „nicht Claude“. Der Claude-Textur-Pass 3eb63519 ist eine andere
Variante mit der alten Geometrie und Texturen.

Alle erreichbaren lokalen refs, reflogs und benannten GLB-Objekte sowie
Remote-Head-Namen geprüft: keine dritte ChatGPT-Highpoly-Variantenquelle
nachgewiesen; `feature/nature-paket` b5a7948c ist Claude. Der Mac war
nicht erreichbar, uncommittete Dateien oder separate nicht gepushte
Codex-Arbeit dort können daher nicht ausgeschlossen werden. Keine Assets,
Laufzeitpfade, Pakete, Modelle oder Spielstände verändert. Keine erneute
GPU-/Build-Arbeit. Klärung der konkret gemeinten Quelle erforderlich,
bevor eine andere Variante als autorisiert ausgegeben wird.

**Eigentümerentscheidung 28.12. 23:22:** „Die hochdetaillierten Bäume von
18:23“ bestätigt. Separate native Version `20261228-playable-trees-0f0f728d`
verwendet exakt `0f0f728d541ad001b0a14cc68d0cc58eb628e73f` für sämtliche
13 Baumfamilien (39 LOD-Dateien; alle 13 mit Bildtexturen), inklusive 15
Git-blob- und SHA256-geprüfter relativer Bildabhängigkeiten. Die übrigen 31
Vegetationsfamilien, alle 622 bisherigen Nicht-Baum-Dateien und die EXE
bleiben exakt unverändert. Manifest 676 Dateien, Katalog weiterhin 129
Originale. `tools/forest_testfield_select_trees.py` erzeugt diese explizite
Variante reproduzierbar aus dem bestehenden Paket. Native Instanz PID 24136
reagiert; tatsächliche Logzeilen zeigen 44 Schneekappen, Birke A 8698 statt
689 Schneeflächen-Quellfaces, Kiefer A 7062 statt 984, High-VFX bereit,
keinen Fehler beim Laden. Dauerhafter Desktop-Starter auf diese Version
umgestellt. Keine erneute Kompilierung erforderlich. Visuelle Nutzerabnahme
weiterhin getrennt.
