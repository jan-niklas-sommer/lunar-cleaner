# E92 – Bevy-Materialabnahme, 26.12.2026

**Tatsächlicher Render:** Bevy 0.20.1, optimierter Offline-Dev-Build
(`cargo build --locked --offline --example nature_showcase`, debug=0,
incremental=0). RTX 2070 SUPER / Vulkan / Windows 11 / Ryzen 9 3900X.
EXE-SHA256 `2E96868886D5FA426F6AF754E24C293DAEAECF067A67D4FAF582185DAA18816A`.
Scene(0) aus allen 16 finalen GLBs und dem unveränderten Spiel-Handschuh.
AppExit Success; keine Import-/Renderfehler. Sichtprüfung aller vier PNGs.

## Bilder

- [Sonne Übersicht 1680×1050](sun-overview.png)
- [Schatten Übersicht 1680×1050](shade-overview.png)
- [Sonne Detail 1280×920](sun-detail.png)
- [Schatten Detail 1280×920](shade-detail.png)

Vergleich identischer Kameras, Modelle, Metrik und Materialien. Die
Sonnenlichtstärke (7500 lx) und Farbe #D6E6FF entsprechen E69; das
Review-Fülllicht liegt absichtlich bei 650 (E69-Farbe #90A9D0) für eine
sichtbare verschattete Probenfläche. Ein tatsächlich gerenderter
Schattenwerfer links nimmt das direkte Licht aus derselben Anordnung;
kein nachbearbeitetes Verdunkeln. Der Handschuh bleibt unverändert im
Metermaß, das Schwarz-Weiß-Lineal misst einen Meter in 10-cm-Abschnitten.

## Erkenntnisse und Nacharbeit

[Erste Schattenaufnahme vor Palettenkorrektur](before-shade-overview.png)
und [erste Sonnenaufnahme vor Shader-Warmup](before-sun-overview.png).
Diese Zwischenstände sind **kein** identisches Beleuchtungs-A/B:
der erste Test arbeitete mit warmem 34.000-lx-Licht und hellem Fülllicht;
in seiner Sonnenaufnahme waren noch nicht alle PBR-Pipelines fertig.
Die Kronen schienen dadurch zu schweben und die Eisfläche fehlte. Das
manifeste Mesh hatte korrekte Bodenanker; die nachfolgende Schattenaufnahme
zeigte dazugehörige Stämme/Eis. Die Review wartet nun nach bestätigtem
Assetimport auf 240 Frames vor der Sonne und weitere 120 im Schatten.
Beide endgültigen Bilder zeigen alle verankerten Baumstämme und Ice002.
Die Originalalbedos waren außerdem auffällig gelb/neongrün, daher
wurden Kiefer/Birke/Busch anhand der gemessenen Ausgangschromata
entsättigt und kühler eingefärbt, ohne Alpha und Luminanzstruktur zu
verlieren. Das ist jetzt sichtbar konsistent mit Eis, Gummi und Stein.
Die Moos-Variante ist ein flacher, dichterer unregelmäßiger Graspatch
(sechzehn CC0-Quellbüschel, ca. 6,6 cm hoch), kein fotorealistisches Moos.

**Masken und Licht:** gezackte, löchrige Blattkarten sind tatsächliche
Cutout-Geometrie der stilisierten Vorlagen; ihre Schatten folgen der
Kronensilhouette. Keine blend-sorting Flächen, keine schwebenden Wurzeln
im finalen Szenenbild. Die dunkle Verschattung ist tatsächlich sichtbar;
in der späteren Welt muss die Lesbarkeit der Bewuchsgruppen bei
verschiedenen Lichtlagen weiter geprüft werden. Der Handschuh ist
bei Detailentfernung gut erkennbar, auch wenn er im 20-m-Überblick
naturgemäß klein ist.

**Ice002:** GL-Normalmap, Roughness und getönte Albedo auf einer 11×2,8m
Testfläche mit 1-m-UV-Periode. Im Sonnen-/Schattendetail zeigt das
Material Relief/Struktur. Keine auffällige rechteckige Kachelgrenze in
diesem Render; polygonartige Riss-/Eisstruktur wiederholt sich sichtbar.
Daher nur Detailtextur/Mischmaterial, nicht als einziges uniformes
flächenweites Planeteneis. E98/E107 prüfen spätere Weltmischung, Flugsicht,
LOD/Instanzierung und Wiederholungen in tatsächlichem Relief.

## Geprüfte Deskriptoren aus dem realen AssetServer

| Dateien | GPU-Format | Maße | Mips je Bild |
|---|---|---|---:|
| pine/birch bark normal | Rgba8Unorm | 512² | 10 |
| pine/birch bark, flowers, bush_leaves, grass | Rgba8UnormSrgb | 512² | 10 |
| pine/birch leaves, rocks | Rgba8UnormSrgb | 1024² | 11 |
| ice_color | Rgba8UnormSrgb | 512² | 10 |
| ice_normal | Rgba8Unorm | 1024² | 11 |
| ice_metallic_roughness | Rgba8Unorm | 512² | 10 |

Alle 13 **einmalig geladenen** Texturpfade und ihre Deskriptoren stimmten
mit dem Manifest überein (34.952.516 Byte berechnete unkomprimierte
RGBA8-Mipketten, 7.516.589 Byte komprimierte Texturdateien). Das ist
keine Messung gesamten VRAMs oder der Leistung im späteren Wald.
Offline-Validator ohne Befund: 16 Modelle, 20.080 Dreiecke,
20.163 Vertices, gültige Anker/BBox/Normalen/Tangenten/Winding/Mips
und Herkunftsprüfsummen. E92-Naturbibliothek importiert erfolgreich.
Platzierung, Kollisionsfreiheit, weite Sicht und gemeinsame Welt
sind ausdrücklich E104/E107, nicht durch diese Standalone-Szene abgedeckt.
