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

### Zweite gezielte optische Korrektur nach a494da9 (noch nicht nativ geprüft)

Reservierung E226-COAST-ART-CANDIDATE erneut auf `179c1bc` bestätigt. Die
Originalbilder [326bfc4 B](../review/e226/326bfc4/rim-painted.png) und
[a494da9 B-only](../review/e226/a494da9/rim-painted-cozy-hud.png) wurden
nochmals direkt betrachtet/CPU-dekodiert. Der
[echte a494da9-Szenenbeleg](../review/e226/a494da9/scene.txt) bestätigt
Seed42, Frame900, CandidateId 4/704/1047 pine_a Released, 360,152527 m³,
Teich 0,8090 m, unveränderte Rim-Supporthöhe, exakt dieselbe absolute
Augen-/Blickrichtung und 2 echte Quittungen bei der Vorbereitung.
Kein neu gestarteter A/B- oder GPU-Lauf. Die HUD-Form ist verändert,
**die ausgewählten sichtbaren Welt-Pixelrechtecke sind davon unberührt**.
Der verwendete Wassershader in a494da9 und in `179c1bc` ist bytegleich
(Git-Blob `2f2f80604156da4a1a20ee8c379fd1719c12c8b4`, SHA256
`3D6E65472A6072A1859D81A22FE2906103E29ED598DC9C7C6C40FBDAB188808B`).

| Festes, visuell ausgewähltes ROI (x0,y0,x1,y1) | 326bfc4 B Mittel-RGB | a494da9 B Mittel-RGB |
|---|---|---|
| Teich (726,369,782,401), wie bisher | 156,153 / 166,253 / 158,846 | 155,732 / 165,804 / 164,811 |
| ergänzend fernere Wasserpixel (700,349,760,366) | 156,733 / 166,130 / 158,907 | 156,281 / 165,401 / 164,224 |
| ergänzend nahe sichtbare Teichpixel (706,409,750,429) | 164,076 / 168,480 / 157,849 | 164,026 / 168,980 / 164,725 |
| derselbe trockene Boden (479,391,514,412) | 177,559 / 154,989 / 134,072 | 177,555 / 154,981 / 134,083 |
| gleicher himmlischer Streifen (330,8,1130,96) | 169,366 / 199,738 / 227,264 | 169,365 / 199,738 / 227,264 |
| Vordergrund-Eis (700,525,1000,600) | 210,292 / 210,634 / 206,926 | 210,291 / 210,634 / 206,926 |

SHA der unveränderten 1280×720-Originale: 326bfc4 B
`89B3F3022E523615966F2F2F13A9A76CE621185480C9F9333CDBD527C92B4C0B`,
a494da9 B `E601BCAD6A90E3B23C62DC2A8E82A270697B83510856B05C933592560B6D7FD7`.
Gleiches sichtbares Rechteck, keine Segmentierung pro Material oder
physikalischer Radiometrienachweis. Teich-Mittel-Blau um **5,965** Stufen
angehoben; B−G von −7,407 auf −0,993, G−R praktisch unverändert bei
10,100 / 10,071. Mittlere HSV-Sättigungszahl (pro Ausgabepixel
`(max(R,G,B)-min(R,G,B))/max(1,max(R,G,B))`) sogar .0626 → .0612;
gewichteter sRGB-Helligkeitswert 163,571 → 163,591. Die erste Korrektur
hat tatsächlich den Farbton abgekühlt, aber **kaum Farbe/Lesbarkeit
zurückgegeben**. Warmes Erdreich, Himmel und Vordergrund bleiben in
vergleichbaren Regionen nahezu unverändert. Sichtbefund: jetzt ein
etwas neutraleres kaltes Grau statt Grau-Grün, immer noch kein klarer
mineralisch-türkiser Wasserkörper. Keine Schlussfolgerung zur Leistung.

**Konkreter optischer Engpass:** Im echten vorgeschalteten Bevy-PBR
`bevy_pbr-0.20.1/src/render/pbr_functions.wesl::apply_pbr_lighting`
überlebt `in.material.base_color.a` als Ausgabealpha. Die tatsächliche
`AlphaMode::Blend`-Wasser-Materialregistrierung in
`src/planet/coast/render.rs` wählt `MeshPipelineKey::BLEND_ALPHA`
(`bevy_pbr .../material.rs`), mit `BlendState::ALPHA_BLENDING`,
unverändertem transparentem Tiefenschreibverhalten (`.../render/mesh.rs`).
Die tatsächliche Vordergrundwasserfarbe wird daher gegenüber dem
sichtbaren warmen Hintergrund nach Alpha gemischt. Schon bei der realen
Teichtiefe 0,809 m ist die Basismischung .466756 vor Grazing; auch ein
stärker blaues lineares Pigment kann bei erheblicher warmer
Grund-/Lichtbeteiligung weitgehend grau erscheinen. Die reine
Pigmentkorrektur hat genau das beobachtbar nur teilweise verbessert.
Die einzelnen PBR-, Specular-, Fog- und Substratanteile wurden nicht
aus dem RGB-Bild isoliert; deshalb keine vorgetäuschte Rückrechnung.

**Zweiter Versuch:** bewusst keine weitere Erhöhung des RGB-Literals,
keine Emission, kein Post-Lighting-Farbtrick. Stattdessen derselbe
physisch vorhandene Wasserkörper mit einer kleinen zusätzlichen
**optischen** Absorption nur in der tatsächlich nassen tieferen
Innenfläche und nur frontseitig (Blick von oben). Bestehende Alpha-
Formel als `base_alpha` exakt beibehalten, nur addieren:

```
interior = smoothstep(0.17, 0.85, depth)
absorption = art * select(0.0, 1.0, is_front)
           * interior * (1.0-deep) * 0.20
alpha = base_alpha + absorption
```

Die ursprüngliche Schaum-/Randzone läuft bis Tiefe .17 m aus. Bis dort
ist `interior` **exakt null**; somit auch kein dunkler künstlicher
Saum, kein Sprung am flachen Rand. Bei `art=0` und für jede Rückseite
ist der Extraterm exakt null. Damit bleiben ursprünglicher Standard,
alle bisherigen Rückseiten-/Unterwasser-Fog-Parameter, echte Wellen-,
Schaum- und Randalphas sowie Formen und tatsächliche Wassermengen
unberührt. Zusätzliche optische Absorption verschwindet zum bisherigen
tiefen Grenzwert wieder; keine neue opaque Scheibe. RGB-Pigmente,
PBR-Licht-/Reflexions-/Rauheitswerte, reale Schatten, Reflektion,
Tiefenformel, Mesh, Clipping, Ownership, Bewegung, Physics und
Licht-/Fog-Registrierung sind unverändert. Die Absorptionskurve ist ein
offensichtlich lokaler Kunstparameter, keine Simulation neuer
Wasserzusammensetzung oder Behauptung einer exakten Beer-Lambert-Messung.
Keine Eingriffe in Doti/Natur/Küste oder Claude-Assets.

### Tatsächlich ausgeführte statische Prüfung der Absorption

Exakt der oben genannte eine Shaderhunk: tatsächliche vollständige
Rückersetzung auf den alten Ausdruck ergibt den **byteidentischen**
Wassershader vom a494da9-Nativbeleg. Neue Shader-SHA256
`AD401390560EFD89C52942B1AA9BB96DAE6AE4D13603A77A1A15C8F260CAD7D5`.
Keine Bibliothek/Binding/Syntaxänderung außer den vorhandenen
`let`-/`smoothstep`-/`select`-Operationen. `git diff --check` bestanden.

CPU-Zahlentest mit 1.207 verschiedenen Tiefenwerten (0…120 m, Raster .01
bis 12 m plus exakte .012/.17/.170001/.809/.85 etc.), je fünf art-,
Grazing- und Ripplewerten sowie beiden Seiten. Bestehende reale
Edge-/Schaumformeln und Alpha-Clamp [.20,.83] wurden verwendet.
**301.750** ausgewertete Fälle; darunter **60.350 art=0**, **5.000
Randfälle Tiefe≤.17** und **150.875 Rückseitenfälle** exakt unverändert
(auch gepacktes f32). Diese Teilmengen überlappen sich. Alle Werte
endlich und in der unveränderten Alpha-Grenze. 250 feste
Interior-Tiefenkurven (art/View/Ripple/Seite) monoton nicht abnehmend
after .17 m, derselbe tiefe Grenzwert. Theoretisch folgt außerhalb der
Schaumzone die monotone Tiefe aus `base=.35+.34*deep+grazing*.13` plus
`k*S(depth)*(1-deep)`, `0≤k≤.20`, `0≤S≤1` und monotonem S: der
Deep-Anteil hat Steigung mindestens `.34-.20>0`, der zusätzliche
S-Anteil ist nicht negativ. Der bestehende Schaumsauslauf selbst wurde
nicht nachträglich monotonic-gezwungen. Max. beobachteter Alpha-Anstieg
.129945, größtes tatsächliches Alpha .82, verbleibende Mischung
mindestens 18 % Hintergrund; unveränderter Clamp .83 bleibt.

| Tiefe m | alte Alpha-Basis | neue Alpha-Basis B | zusätzlicher Term | B bei Grazing=1 |
|---:|---:|---:|---:|---:|
| 0,050 | .358726 | .358726 | .000000 | .488726 |
| 0,170 | .378766 | .378766 | .000000 | .508766 |
| 0,300 | .399110 | .415480 | .016370 | .545480 |
| 0,500 | .427842 | .501547 | .073704 | .631547 |
| **0,809** | **.466756** | **.596701** | **.129945** | **.726701** |
| 2,000 | .569825 | .640516 | .070691 | .770516 |
| 4,000 | .647524 | .672510 | .024986 | .802510 |
| 8,000 | .684693 | .687815 | .003122 | .817815 |
| tiefer Grenzwert | .690000 | .690000 | .000000 | .820000 |

Alpha-Basis in dieser reinen Zahlentabelle: art=1, Vorderseite,
Grazing=0, Ripple=.5 (Schaum=0). Am dokumentierten echten 0,809-m-Punkt
steigt damit der Wasserfarbanteil in dieser vereinfachten Alpha-Basis
von 46,68 % auf 59,67 %, noch immer 40,33 % Hintergrund (bei Grazing=1
27,33 %). Kein behaupteter tatsächlicher neuer Bildpixel, weil die
Tiefen an jedem Pixel, PBR und Komposition nicht separat gemessen wurden.

**Erwartung / offen:** mehr sichtbarer eigener kalter Mineral-Türkis-Anteil
bei wahrnehmbarer Transparenz und weiterhin differenzierter Tiefe. Ob das
Bild tatsächlich deutlich weniger grau ist, bleibt zu sehen: im späteren
kombinierten freigegebenen Lauf exakt dieselbe Szene/ROI vergleichen,
Zusatzabsorption auf reale flache und tiefere Stellen sowie Sicht auf den
Boden bewerten; an Rand, Glints und Unterwasser keine Verschlechterung.
Falls weiterhin primär das Beleuchtungs-/Substrat- oder Terrainbild
begrenzt, nicht weiter blind Alpha oder Farben hochdrehen; an
zuständige E226/E108/Material-/Lichtrunde übergeben. WESL-Compiler/integrierte
GPU-/Alpha-/Fog-Abnahme dieser neuen Variante **nicht** ausgeführt.
Keine zusätzliche native Probe, keine Performance- oder finale
E226-/E108-Abnahme; dieses Teilpaket bleibt ein fachlich begründeter
Candidate-Entwurf.

### Reale opt-in Wasser-Teilprobe e3b4204
Ein B-only-Run 1280x720, frame900, tatsächliches WESL gerendert, Exit0.
Gleiches echtes Volumen/Teich/Terrain und Kamera. Unverdeckte ROI
(726,369,782,401) RGB 155.732/165.804/164.811 -> 151.065/169.297/170.219,
mittlere HSV-Sättigung .06121 -> .11351; sichtbar klareres Türkis.
[Original](../review/e226/e3b4204/README.md), darin ist das neue HUD
ausdrücklich wegen vertikalen Zeichenumbruchs verworfen. Nur die
isolierte Wasser-Optik auf Main, nicht das untersuchte HUD. E226 bleibt offen.
