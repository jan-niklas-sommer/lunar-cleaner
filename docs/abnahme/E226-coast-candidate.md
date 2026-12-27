# E226 Coast: vorsichtiger Mineral-Türkis-Entwurf (nur Candidate)

**Offen, statischer Farbparameter-Nachweis.** Basis `aa04130`, reservierter
Teilauftrag E226-COAST-ART-CANDIDATE. Keine Änderung der Spiellogik, des
E108-/Natur-Renderers, anderer Shader oder fremder Studio-/Claude-Assets.
Keine neue native Probe in diesem Paket; umfangreiche Sicht-/Performance-
Prüfung bleibt auf Nutzerwunsch für die kombinierte Endprüfung.

## Konkreter Ausgangsbefund aus dem echten Spiel

Im [vollständigen nativen Rim-A/B auf `326bfc4`](../review/e226/326bfc4/README.md)
war der Baum tatsächlich freigegeben, Nettoabtrag 360,152527 m³, echte
Teichtiefe 0,8090 m, Augen-/Blickrichtung identisch. Beide Prozesse 2/2
mechanisch bestanden. [Standard-PNG A](../review/e226/326bfc4/rim-baseline.png)
und [E226-PNG B](../review/e226/326bfc4/rim-painted.png) wurden tatsächlich
betrachtet. In B kam der warme Boden wesentlich besser zur Geltung, das
Becken wirkte jedoch gedämpft graugrün, kaum wie ein einladender kalter
Mineral-Türkis-Kontrast. Die ausgewählten Punkte aus den Original-PNGs
([unveränderter Audit](../review/e226/326bfc4/audit.json), sRGB-Ausgabe,
keine Materialsegmentation/physikalische Leuchtdichtemessung):

| gleiches Pixelrechteck (exklusive rechte/untere Grenze) | A Mittel-RGB | bisheriges B Mittel-RGB |
|---|---|---|
| sichtbarer Teich, x726–782 / y369–401 | 105,98 / 127,99 / 140,63 | 156,15 / 166,25 / 158,85 |
| trockener Boden, x479–514 / y391–412 | 126,56 / 125,84 / 129,10 | 177,56 / 154,99 / 134,07 |

Der B-Teich ist deutlich heller, sein Blau liegt im Mittel dennoch 7,40
sRGB-Stufen unter Grün. Die Farbdifferenz zum warmen Boden ist nicht so
klar wie beabsichtigt. Das ist die gemessene Bildbeobachtung; keine
Behauptung, den exakten PBR-Beitrag eines einzigen Pixels aus den Bildern
rückgerechnet zu haben.

## Ursache und kleinstmöglicher Vorschlag

Der [tatsächliche Wassershader](../../assets/shaders/coast_water.wesl) war
bei der ursprünglichen Sichtprobe und auf der aktuellen Ausgangsbasis
bytegleich (Git-Blob `3785fe56652e39fb69f58562b2b0f2a246619aa9`, SHA256
`473612CF7E250FAB40255E9CCC90CBAC771B57A90B7366E3DDF78A662EDB5064`).
`src/planet/coast/render.rs` liefert echte UV-Tiefe aus dem gültigen
freigelegten Profil und verwendet schon `ExtendedMaterial<StandardMaterial,
CoastExtension>` mit `AlphaMode::Blend`. Sein bestehendes `params.z`
ist ausschließlich `palette::e226_weight()` (0 normal, 1 ausdrücklicher
A/B-Entwurf). Der Shader berechnet `deep = 1-exp(-depth*0.52)` und mischt
Shallow/Deep-Pigment, danach die unveränderte Schaumfarbe, Ripplevariation
und Grazing-Anteil; erst dann native Bevy-PBR-Beleuchtung, Fresnel und
Bildnachverarbeitung. Der warme E226-Grund (lineare Basispigmente im
Eisshader `.31/.18/.115`) bleibt durch das echte Wasser sichtbar; das
bestehende warme E69-Rig und die vorhandene transparente Lichtmischung
können die geringe B−G-Differenz des ursprünglichen Candidate-Pigments
leicht in einen gräulich-grünen Eindruck verschieben. Beispielsweise liegt
bei einer realen Tiefe von 0,809 m der unveränderte Basismischwert für
Alpha vor Fresnel-/Schaum-/Seitenfaktoren bei 0,466756. Das ist eine
plausible Erklärung der Beobachtung, keine gemessene Isolierung von
Material, Beleuchtung und Umgebung im fertigen Bild.

**Änderung nur zweier bereits vorhandener numerischer Candidate-Endpunkte
(alle Werte lineare RGB, nicht Ausgabe-sRGB):**

| Endpunkt | Baseline art=0, exakt gleich | bisheriges Candidate art=1 | neues Candidate art=1 |
|---|---|---|---|
| Shallow | .075/.32/.37 | .055/.48/.49 | .040/.46/.62 |
| Deep | .018/.14/.22 | .016/.25/.40 | .014/.23/.49 |

Leicht weniger Rot/Grün und gezielt mehr Blau im Pigment, nicht mehr Licht,
Deckkraft oder Selbstbeleuchtung. Die Farbe soll an klare kalte
mineralisch-türkise Wasserflächen erinnern, ohne neonartige Glühwirkung.
Kein neuer Pass, keine neue Zeitquelle, keine Textur. Beide Kandidatenwerte
bleiben deutlich unter 1 (maximal .62); die bestehende helle Schaumfarbe
bleibt davon unberührt. Shallow heller und türkiser, Deep sichtbar dunkler
mit höherem Blau-zu-Grün-Verhältnis. Die sonstigen vorhandenen Schaum-,
Grazing- und Fresnel-Farben bleiben unberührt. Keine Änderung von Normalen,
Ripplephase/Footprint, Materialparametern (Rauheit, Reflectance, Clearcoat,
metallisch), PBR-Aufruf, Schatten, Alphaformel, Tiefenformel, Geometrie,
Clipping, tatsächlicher Wasserbesitz-/Übergabelogik, Unterwasserfog,
Kamera, Spieler/Fahrzeugphysik und Licht-Rig. Die realen sichtbaren
Eiswandstreifen und kantigen Geländeformen sind nicht Bestandteil dieses
kleinen Farbentwurfs und werden damit nicht verdeckt.

## Tatsächlich ausgeführte statische CPU-Prüfung

- Unveränderten Quelltext des Ausgangs-Blobs und SHA256 gegen den früheren
  nativen Beleg geprüft. Im neuen Shader ausschließlich zwei zuvor je einmal
  vorhandene `vec3<f32>`-Endpunkte ersetzt. Durch exakte Rückersetzung
  beider Literale wird **der vollständige Ausgangs-Shader byteidentisch**
  wiederhergestellt. Neuer Shader SHA256
  `3D6E65472A6072A1859D81A22FE2906103E29ED598DC9C7C6C40FBDAB188808B`.
  Keine geänderte Syntax, Bindings oder Shader-Abhängigkeit, nur endliche
  f32-Literale derselben Typen. `git diff --check` bestanden.
- Aus den tatsächlichen alten/neuen `mix`-Ausdrücken beide Endpunkte
  extrahiert und die RGB-Arithmetik **bis vor** `apply_pbr_lighting`
  in Python/CPU nachgerechnet. 17.550 ausgewertete Kombinationen aus
  130 Tiefenproben (0…120 m inkl. 0,809 m), fünf Art-Werten (0,.25,.5,.75,1),
  drei Schaumwerten (0,.17,.34), drei Ripplewerten (0,.5,1) und drei
  Grazing-Werten (0,.5,1). Diese Kombinationen überdecken konservativ
  auch nicht zugleich auftretende Shader-Zwischenwerte. Alle Werte endlich,
  im Bereich 0…1; beide Pigment-Tiefenkurven monoton nicht zunehmend in
  jedem Kanal. Für alle 3.510 art=0-Fälle exakte numerische Gleichheit
  (Python-Rechnung und abschließendes identisches gepacktes f32-RGB).
  Für art>0 in jeder geprüften Kombination R und G nur fachlich vorgesehen
  niedriger, B höher und Differenz B−G größer (kleinste geprüfte B-Erhöhung
  0,007538). Die mathematische Baseline-Gleichheit gilt für alle zulässigen
  Eingaben, da die art=0-Endpunkte und sämtliche nachfolgenden Rechenschritte
  unverändert sind. Keine Behauptung über bitidentischen GPU-Code oder
  Shadercompiler-Output ohne tatsächlichen Build.

Repräsentative echte Tiefenzahl für die dokumentierte Szene, bei
art=1, **vor** Schaum/Ripple/Grazing/PBR/Alpha-Komposition; dazu weitere
reine mathematische Tiefenproben (nicht native Einzelpixel):

| Tiefe m | zuvor R/G/B | danach R/G/B | B−G zuvor → danach | Alpha-Basis gleich |
|---:|---|---|---|---:|
| 0,000 | .055000/.480000/.490000 | .040000/.460000/.620000 | .010000 → .160000 | .350000 |
| 0,809 | .041607/.401018/.459094 | .031072/.381018/.575358 | .058076 → .194340 | .466756 |
| 2,000 | .029785/.331295/.431811 | .023190/.311295/.535949 | .100516 → .224655 | .569825 |
| 8,000 | .016609/.253590/.401405 | .014406/.233590/.492029 | .147815 → .258439 | .684693 |
| 24,000 | .016000/.250001/.400000 | .014000/.230001/.490000 | .149999 → .260000 | .689999 |

WESL/GPU-Kompilierung nicht ausgeführt; die Änderung führt keine neuen
WESL-Konstrukte ein. Die Zahlen sind keine Vorhersage des tatsächlichen
Pond-Pixelwerts, da bestehende native Beleuchtung, Tiefenverläufe,
Transparenz, Tonemapping und Hintergrundfarbe erhalten bleiben. Kein
Beweis der endgültigen visuellen Stärke allein aus dieser statischen
Rechnung.

## Nächster gemeinsamer nativer Prüfschritt, erst nach Freigabe

Gleicher seed42/Rim-Augenstandort, bestehender legitimer E97-Vorbereitungspfad
und passende eingefrorene EXE/Assets in der kombinierten Sichtprüfung.
Normaler art=0-Look muss unverändert sein; E226-Candidate soll in der
Teichmitte deutlicher kühl mineralisch-türkis gegenüber warmem trockenem
Grund sein (B−G im gleichen Bildbereich anheben, nicht Neon oder
undifferenzierte Farbscheibe). Glints, Tiefenwirkung, Schaum, reale Beleuchtung
und auslaufender Rand in einer wirklichen flachen und tieferen Stelle
beurteilen; Geometrie/Wasserfläche/Quittungen müssen identisch bleiben.
Falls der alte gedämpfte Eindruck über alpha-blend trotz des neuen
Pigments unverändert bleibt, nicht eigenmächtig Deckkraft erhöhen oder
Licht/Geometrie fälschen; beobachteten Engpass im zuständigen E108-/E226-
Handoff dokumentieren. Alle native/visuelle Abnahme, E108 und E226 bleiben
hier offen. Kein zusätzlicher A/B- oder Performance-Lauf in diesem Auftrag.

### Tatsächlicher Kandidat nach zwei Farbendpunkten
Ein B-only-Run a494da9/900 Frames, 1280x720, unveränderte Szene und echter
Abtrag, Exit 0. [Bild und Receipt](../review/e226/a494da9/README.md).
Wasser etwas kühler, weiter gedeckt; eckige Eiswände bleiben erkennbar.
Kein neues A/B, kein Performanceurteil, kein E226-Gesamtabschluss.
