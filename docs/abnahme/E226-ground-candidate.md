# E226 – bodenseitige Farblesbarkeit, enger Art-Kandidat

Stand der Ausgangsanalyse: Main `cacc68d`, reserviertes E226-GROUND-ART-CANDIDATE.
**Optischer Entwurf, noch keine neue native Sichtabnahme.** Keine neue
Geometrie, keine neue Bodentextur, keine zweite Lichtquelle, keine
zusätzlichen Modelle oder Vegetationsflächen. Nur `ice_layers.wesl`.

## Tatsächlich betrachtete Originale

- [326bfc4 Rim A](../review/e226/326bfc4/rim-baseline.png), SHA256
  `A49C802C01A34C7372614204CF9C3880FEEE82A68EE22B0CAF220619887024E3`
- [326bfc4 Rim B](../review/e226/326bfc4/rim-painted.png), SHA256
  `89B3F3022E523615966F2F2F13A9A76CE621185480C9F9333CDBD527C92B4C0B`
- [4384a40 Rim B mit echter Cozy-HUD](../review/e226/4384a40/rim-cozy-hud.png), SHA256
  `665023D943663107243897A5F4579B5E062C004B0A397AF3D8D125293BB90A6C`
- [4384a40 echtes normales E183-Volume-Foto](../review/e235/4384a40/foto.png), SHA256
  `963668A85DC5A76EA3A0843CFFF195E83D097B5BFC782033C2C7658458085474`

Die drei Rim-Aufnahmen zeigen dieselbe reproduzierbare Welt und Kamera:
Seed 42, echter freigelegter `pine_a` (Face 4 / x704 / y1047), 360.152527 m³
bestätigter Abtrag, 0.8090 m echtes Wasser. Die native neue B-Wasserprobe
zeigt klareres Teal bei unverändertem Weltzustand, die HUD-Aufnahme ist
bereits separat abgenommen. Der jüngste B-Schnee ist dagegen fast neutral
hellgrau; auch die weiten sichtbaren Schneeflächen wirken im Verhältnis zur
alten kühlen Baseline und zum gemalten Himmel ausdruckslos. Die braune
freigelegte Fläche ist bereits klar warm und farbig, aber flach; die wenigen
tatsächlich vorhandenen Naturinstanzen bestimmen die Bildkomposition.
Die makroskopischen blauen Eisplatten und Kanten sind keine neue
Farbfehlerdiagnose, sondern reale bzw. separat zu prüfende E227/E99-Geometrie.

Aus den **Original-PNGs** wurden die RGB-Bytes mit einem unabhängigen
PNG-Decoder (Python Standardbibliothek, IHDR/IDAT/PNG-Filter, kein Bildfilter
oder Screenshot der Anzeige) ausgewertet. Unten sind die vorab fest
gewählten, HUD-freien Rechtecke als `[x0,x1) × [y0,y1)` bei 1280×720 angegeben.
Y = Rec.709-gewichtete sRGB-Byte-Helligkeit (deskriptiv, keine lineare
physikalische Leuchtdichte), S = mittlere HSV-Sättigung, Y±σ räumliche
Streuung, **kein** zeitliches Rauschen oder Performancewert.

| ROI | Rim A 326bfc4 RGB / S / Y±σ | Rim B 326bfc4 | Rim B 4384a40 |
| --- | --- | --- | --- |
| Vordergrundschnee x365:830 y479:620 | 185.166/194.863/205.193 / .0976 / 193.547±1.838 | 208.873/209.208/205.544 / .0177 / 208.872±1.125 | 208.873/209.208/205.546 / .0177 / 208.872±1.124 |
| Oberer Schneehang x337:443 y258:297 | 181.564/190.796/201.085 / .0971 / 189.576±3.276 | 205.625/205.773/202.183 / .0179 / 205.483±1.806 | 205.625/205.774/202.184 / .0179 / 205.483±1.805 |
| Freier brauner Boden links x401:428 y427:440 | 130.954/129.114/132.601 / .0263 / 129.757±.874 | 182.906/158.974/138.613 / .2422 / 162.592±.751 | 182.906/158.980/138.635 / .2420 / 162.598±.755 |
| Freier brauner Boden rechts x639:668 y400:420 | 112.060/110.314/113.100 / .0249 / 110.886±1.173 | 171.712/146.717/127.291 / .2587 / 150.629±.912 | 171.702/146.717/127.378 / .2581 / 150.633±.913 |
| Dunkle Eiswand x675:753 y251:271 | 34.247/47.381/65.372 / .4767 / 45.887±2.959 | 52.141/66.573/88.538 / .4115 / 65.091±5.350 | 52.142/66.637/88.560 / .4116 / 65.138±5.363 |
| Wasser x726:782 y369:401 | 105.984/127.987/140.633 / .2465 / 124.222±2.155 | 156.153/166.253/158.846 / .0626 / 163.571±1.314 | 151.069/169.300/170.230 / .1135 / 165.491±1.501 |
| Himmel x460:580 y40:70 | 21.427/29.596/49.631 / .5758 / 29.306±8.630 | 166.001/198.343/227.454 / .2702 / 193.569±.938 | 165.999/198.344/227.454 / .2702 / 193.570±.938 |

B ist beim Schnee und Boden zwischen diesen beiden echten Renderständen
praktisch unverändert. Beim Vordergrundschnee kippt B−R von A **+20.027** zu
B **−3.327**, am Hang von +19.521 zu −3.441. Das ist ein belegter Verlust
kalter Farblesbarkeit, nicht bloß ein Wunsch nach mehr Sättigung. Im echten
normalen E235-Foto (andere Kamera, 1600×900, kein Art-Kandidat) zeigt der
helle Schnee links außerhalb des Decks x1:101 y556:588 weiterhin
184.463/194.209/204.650, S .0987, B−R +20.187. Der normale Standardhimmel
allein verursacht den chromatischen Verlust also nicht; das Foto ist kein
exakter Rim-A/B-Vergleich.

Der warme Boden ist bereits deutlich bunter als A. Das lokal oliv getönte
Areals am echten Baum trägt in B z.B. x540:575 y398:414 RGB
170.505/161.441/134.373 statt des nackten wärmeren Bodens
182.906/158.980/138.635. Diese Bereiche enthalten realen Einfall und Schatten,
keine pixelgenaue Klassifikation der Tints. `nature_tint()` liest **nur**
freigegebene echte E104/E107-Kandidaten aus den Packed Buffers,
begrenzt durch Gesamteisdicke, Wandnormalen, lokale Radial-/Transversal-
Entfernung und die vorhandene Stärke. Die Kandidatenpalette im bestehenden
`nature_tint_rgb`, der echte Radius, die Auswahl freigelegter Modelle und
deren Materialien bleiben unverändert. Mehr tatsächlich grünes Leben braucht
reale Bodenbedeckung und die vorhandene Natur-/E227-Weltaufgabe, keine
flächige künstliche Grünfärbung oder neu erfundene Grasmaske. Die vorliegende
Korrektur nimmt das ausdrücklich nicht vorweg.

## Konkreter Eingriff

Im Quellpfad `pigment()` mischt der bisherige E226-Kandidat beim Schnee
lineares RGB `(0.67,0.82,0.91)` gegen `old_pigment()`. Gleichzeitig trägt das
**bestehende** wärmere Candidate-Rig `#FFE9CF` (linear `(1.000,.815,.624)`)
bei direkter Beleuchtung zu der beobachteten neutral-warmen Färbung bei.
Als rein illustrativer direkter Diffusfaktor (nicht PBR-/Tonemap-Vorhersage)
liegt das RGB-Produkt bisher bei `.670,.668,.568`.

- **Nur Schnee-Diffusfarbe**, vor unverändertem Absorptions-/Wet-/Tintpfad:
  `if snow && params.w > 0.0 { color += (-.07,-.03,+.07) * clamp(params.w,0,1); }`.
  Effektiver art=1-Albedo-Endpunkt `.60,.79,.98`; kurzer, moderater Ausgleich
  statt globalem Colour-Grading oder blauer Leuchtfarbe. Das vereinfachte
  direkte Produkt wird `.600,.644,.611` (gewichtete lineare Intensität ca.
  95.6 % der bisherigen); Ziel ist sichtbar kühler, trotzdem heller weicher
  Schnee mit lesbarem Warm-Kalt-Kontrast zur vorhandenen Erde. Reale
  Raumbeleuchtung, AgX, Reflexion, Normalen und alle bestehenden Farben
  beeinflussen tatsächliche Pixel; keine vorhergesagten RGB-Zielwerte.
  `base = pigment(id)` ist **unverändert**, insbesondere die bestehende
  Emissive-/Bounce- und Rim-Gleichung verwendet weiterhin genau dasselbe
  `base`. Es wurde kein Emissive-Wert geändert, ergänzt oder verstärkt.
- Matte breite Tonwertstaffelung auf Schnee und echtem freiem Boden,
  ausschließlich im bereits vorhandenen Rich-Pfad:
  `broad += art * (0.055*distant + 0.075*cloud)`.
  Vorhandene auflösungsgefilterte 12-m- und 2,4-m-3D-Grains; kein zusätzlicher
  Hash/Noise-Sample. Zusatz maximal ±.065 bei art=1. Altes `broad`-Intervall
  [.77,1.11], neues mathematisches Extrem [.705,1.175]; Werte praktisch
  weniger extrem, weil gefilterte Grains im Bereich [−.5,.5] liegen.
  Unveränderte fine/frost/medium- und Relief-Unterdrückung, Wet-Glanz,
  Roughness und physische Schichthöhen, keine neue kleinteilige Sprenkelung,
  kein zusätzliches Normalenrauschen und keine Boden-Chroma-Änderung.
  Cheap behält dieselben Grundpigmente und lediglich die Schnee-
  Albedokorrektur; echte Eisarten 1–7 erhalten keinen der beiden Eingriffe.

Basis `art=0` führt keine neue Branch-Operation aus; die alten Gleichungen,
alle physischen acht Material-IDs, bed ID8, tatsächliche Absorption,
Wetness-Dekodierung, `nature_tint`/Eligibility, Opazität, Grenze/Scan-
Teal und vorhandene Emissive-Terme bleiben mathematisch exakt. Kein Eingriff
in Geometrie, LODs, Tiefenspeicher/-auftragsrate, Masken, Deckung, Wasser,
Himmels- oder Doti-/Claude-Assets. Der reine Farbwert ist keine neue
Spielmechanik. Das Candidate-Häkchen bleibt der explizite E226-Reviewpfad.

## Tatsächlich ausgeführte statische Prüfung (kein Cargo/GPU)

- Beide exakt eingefügten Zweige entfernt und `var broad` auf vorheriges
  `let broad` zurückgeführt: **gesamter kanonischer Shader bytegleich** zum
  Original `cacc68d`. Alter LF-SHA256
  `87ddb2f4a4a3e2f5ac9674bca54d64b22fa2ea363d3ea7eaf46cec5410d0908c`,
  neuer LF-SHA256
  `a3a3feaf8d9e3a09b8d9d6b5bb6def139e938c3cb2673b749109a2481592d49e`.
  Keine sonstigen Shader-Änderungen. Rohdatei-SHA (CRLF-Checkout)
  `1690bd622f1ceb093f6761835802edb50d39fd42d4ccc83d40547f917ded8c14`.
- **36.450** statische Python-f32-Referenztupel mit den aus dem echten
  Shader gelesenen alten/neuen Materialtabellen: 9 IDs, art 0/.25/.5/.75/1,
  Cheap/Rich, Tiefe 0/.25/12 m, Schichtdicke .005/.08/2 m, Wet 0/.5/1,
  fünf Grain-/Wand-/Border-Kombinationen einschließlich Extremen, tatsächliche
  Grove-Tintfarbe und Tintstärke 0/.67/1. Die geänderten Formeln und die
  unveränderte anschließende Absorptions-, breiten Tonwert-, Wet-, Tint- und
  Scanner-Mischung in f32-Einzelarithmetik nachgebildet. **7.290 art=0**
  bitgenau gleich; **28.350** feste Eis-IDs 1–7 genau gleich; **2.025**
  Cheap-Boden und **810** Null-Grain-Bodenfälle gleich; **12.150** Volltint-
  Kontrollfälle unverändert (Teilmengen überlappen). **2.160** echte
  Candidate-Schnee- und **864** Candidate-Boden-Mischfälle tatsächlich
  verändert; keine NaN/negative Grundfarbe, alle getesteten breiten Faktoren
  und Detailgrenzen eingehalten. Das ist eine deterministische statische
  Quellen-/Gleichungsprüfung, kein WESL-Compiler, keine PBR-/GPU-Simulation
  und keine Behauptung identischer nativer Vulkan-Framebuffer-Bits.

**Nächste tatsächliche Sichtprobe** nur mit dem später zentral kombinierten
Build bei gleicher echter Rim-Kamera/Seed/Masse und bei eigener GPU-Freigabe
(keine weitere Einzelserie): prüfen, dass der Himmel/Wasser/HUD-Eindruck
bleibt, der Schnee tatsächlich kühler und hell lesbar ist und die breite
Tonstaffelung nicht künstlich schmutzig oder fleckig wirkt. Freigelegte
Erde bleibt rot-/ockerwarm mit ausschließlich echten lokalen Naturflächen.
Kein neuer Performancevergleich oder finale E226-/E227-Abnahme. Ist im
Originalbild die kleine Flächennatur oder die Schalenform weiterhin der
entscheidende Qualitätsmangel, an die bestehenden Natur-/Geometry-/Asset-
Aufgaben geben statt den Shader weiter blind zu sättigen.

## Central native decision 2026-12-27

Actual B-only rendering on ab41a87 completed reliably with the identical real scene, but the snow remains near-grey and saturation worsened. Candidate rejected; shader restored to the previously accepted water/UI baseline. [Original and quantified result](../review/e226/ab41a87/README.md). No complete E226 acceptance.
