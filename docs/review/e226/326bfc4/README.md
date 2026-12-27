# E226 / E235-CORE – ein natives Rim-A/B-Paar

**Teilnachweis, keine Gesamt-Abnahme.** Am 27.12.2026 auf dem eingefrorenen
Eisplanet-Spielbuild `326bfc4faaa30b0b0c72defae9e278d84d8490ec`,
EXE SHA256 `F5DF7B232F026C4FBC556ACCDC4595E70B5F9C861AE1774DC8591E07B11F2074`,
RTX 2070 SUPER. Entsprechend Nutzerentscheidung nur die unbedingt nötige
Sichtprobe: zwei serielle echte Spielprozesse (`art:rim`, jeweils 900 Frames,
1280×720, Seed42, Solo-Volumenmodus), keine ABBA-, Bewegungs-, Wetter-,
Ultrawide- oder Performance-Serie. Der gleichzeitig laufende zentrale
CPU-Build schließt eine belastbare Performance-A/B-Aussage aus.

## Unveränderte Originalbilder

| A: bisheriger Standard | B: lokaler E226-Entwurf mit E235 |
|---|---|
| [Rim-Original A](rim-baseline.png) | [Rim-Original B](rim-painted.png) |
| ![Rim mit originalem Sternfeld](rim-baseline.png) | ![Genau derselbe Rim mit E235-Himmel](rim-painted.png) |

Die PNGs sind die jeweils vom echten Bevy-Spiel geschriebenen Originale,
nicht bearbeitet, komprimiert, skaliert oder manuell arrangiert. Vollständige
SHA256, Bytezahlen, echte Plan-/Vorbereitungs-/Kameraquittungen, Asset-Hashes
und Bildmessungen in [audit.json](audit.json). Beide Prozesse exit 0,
mechanische Prüfung **2/2 bestanden**, keine Fehler in der Fehlerprüfung.
Der echte E235-Core-Adapter meldete nur in B:

```
REVIEW E226 existing Studio E235 clear reference over original Skybox:
actual sun elevation_deg=48.374 azimuth_deg=40.251 radial orbit=0.0000
fixed decorative phase; no weather/clock
```

Das Bodenmotiv zeigt die deutlich sichtbare ruhige, hellblaue Wolkenstaffelung
statt des ursprünglichen Sternfeldes. Keine sichtbaren Sterne durch den
bodenhohen voll deckenden E235-Himmel; das bestehende Cubemap bleibt laut
Core-Schnittstelle unverändert darunter. Das hier ist **kein nativer
Orbit-Übergangsnachweis**. Der Plan enthält eine Hero-Kamera etwa 91,91 m über
der örtlichen tatsächlichen Oberfläche (`117,519 m × 0,68 + 12 m`). Ab
60 m soll E235 seinen Pass absichtlich ausblenden und das Originalsternfeld
zeigen. Daher war Hero für den allein zulässigen Atmosphären-Nachweis gerade
nicht die passende Kameraposition; Hero wurde nicht gestartet. Rim-Auge
beide Male 1,700001 m über demselben unbearbeiteten tatsächlichen Support.
Die örtliche Licht-/Schattenberechnung ist weiterhin E69; keine Uhr, kein
simuliertes Wetter, keine harte Auswahl mehrerer Wetterzustände.

## Tatsächliche mechanische Identität

| Messwert | A | B |
|---|---:|---:|
| Seed | 42 | 42 |
| CandidateId | Face 4 / X704 / Y1047 | identisch |
| tatsächliches vorhandenes Modell / Stage | pine_a / Released | identisch |
| Meshteile / inherited visible | 2 / true | 2 / true |
| anfängliche Eisdicke am Baum | 2,9300 m | 2,9300 m |
| E97-Nettoabtrag | 360,152527 m³ | 360,152527 m³ |
| tatsächliche Wassertiefe | 0,8090 m | 0,8090 m |
| Eisdicke am freigelegten Baum | 0,0000 m | 0,0000 m |
| Rim-Supportdifferenz | 0,000000 m | 0,000000 m |
| Ledger verdient | 17.705,391956 | 17.705,391956 |
| Augen-/Blickrichtung-Differenz A zu B | – | 0 m / 0 |

Je drei tatsächliche, ausdrücklich beschleunigte opt-in E97-Heat-Aufrufe
zur Vorbereitung: Grove 275,233480 m³, Pond 84,919047 m³ mit je bestätigter
Quittung; die dritte Verbindung lag hier bereits in den bearbeiteten Zellen
und hatte folgerichtig null Nettoabtrag, keinen neuen Receipt und keinen
zusätzlichen Erlös. Keine erfundene dritte Auszahlung, keine reguläre
Spielprogressionsgeschwindigkeitsbehauptung. Identität und Kamera wurden
bis Frame 900 geloggt, nicht nachträglich auf ein Bild montiert.

## Kritische Sichtbeurteilung

- **Erreicht:** echte E235-Malerei in der wirklichen laufenden Spielszene,
  sichtbarer heller Tagescharakter, breite horizontale Wolkenbänke und
  freundlichere Lichtsituation. Die Profilränder heben sich gegen hellen
  Himmel deutlich ab. Dunkelgrau-kalter Boden in A wird wärmeres Ocker/Lehm
  in B; Baumblätter sind etwas besser lesbar, Schatten und klare dunkle
  Eisschichten bleiben. Struktur und Ausdehnung des Teichs ändern sich nicht.
  Die unveränderte HUD-Anordnung bleibt auf beiden Motiven lesbar.
- **Nicht zufriedenstellend als vollständige E226-Art-Direction:** Große
  tatsächlich vorhandene Eis-Plateaus und kantige Silhouetten dominieren
  weiterhin die kahle Umgebung. Der freigelegte Ausschnitt wirkt isoliert;
  ein dunkler einzelner Baum und wenige kleine Pflanzen ergeben noch keine
  lebendige, bewusst rhythmisch aufgebaute Gesamtlandschaft. Der gezackte
  Nah-Rand und mehrere senkrechte Streifen an der Eis-/Wasserwand bleiben
  sichtbar. Aus diesem Stillbild wird keine definitive Ursachen-/Geometrie-
  Klassifikation abgeleitet. Die Teichmitte ist in B eher gedämpft graugrün
  als kräftig einladend türkis; die in E226 angestrebte Farbgliederung ist
  noch nicht über mehrere tatsächliche Biome belegt. Helle Eisfläche bleibt
  groß und relativ einheitlich. Keine Veränderung an Natur-/Küsten- oder
  fremden Modell-/Texturassets in diesem Prüfauftrag.
- **Offen:** gemeinsame Homebase-/Grove-Übersicht, actual ascent/descent,
  andere freigegebene E235-Referenzen in echten zulässigen Spielzuständen,
  Bewegung, Transparentsortierung in weiteren Blickwinkeln, verschiedene
  Grafikeinstellungen und Release-Verifikation. Keine Behauptung über
  Wetter-/Zeit-Simulation, subjektive Hörprüfung oder endgültige Qualität.
  Nutzerwunsch gemäß umfassende Performance-Prüfung erst später.

Zur objektiven Unterscheidung der Bilder wurden feste visuell ausgewählte
rechteckige Pixelbereiche in **beiden** Original-PNGs gelesen (R,G,B:
Mittelwerte auf der 0–255 sRGB-Ausgabe; keine physikalische Lichtmessung,
Materialsegmentation oder Aussage über Renderleistung). Keine HUD-Überlagerung
in den ausgewählten kleinen Bereichen:

| ROI (exklusive rechte/untere Grenze) | A RGB | B RGB |
|---|---|---|
| Himmel (330,8,1130,96) | 25,80 / 33,15 / 54,08 | 169,37 / 199,74 / 227,26 |
| trockener Boden (479,391,514,412) | 126,56 / 125,84 / 129,10 | 177,56 / 154,99 / 134,07 |
| Teich (726,369,782,401) | 105,98 / 127,99 / 140,63 | 156,15 / 166,25 / 158,85 |
| Vordergrund-Eis (700,525,1000,600) | 187,52 / 197,09 / 207,26 | 210,29 / 210,63 / 206,93 |

## Isolations- und Runner-Nachweis

Vor dem eigentlichen Renderpaar gab es einen erfolgreichen Sicherheitsabbruch
(Exit 2, **kein Bild und kein zweiter Prozess**): `Testwelt verweigert: nur
absolute, eindeutige lokale Pfade`. Die markierte Review-Welt war lokal und
absolut (kein UNC/Reparse, korrekter V1-Marker ohne BOM, Profil nach Abbruch
leer). Der alte QA-Runner räumte optionale Prozess-Umgebungsvariablen mit
`.NET SetEnvironmentVariable(name, null, Process)` auf. Tatsächlicher
separater Child-Probe-Test unter PowerShell 7.7/.NET11 belegte, dass dieses
Verfahren einen vorhandenen leeren Wert hinterlässt; die nicht benötigte
`EISPLANET_REVIEW_SEQUENCE` wird vom unveränderten E234-Guard als leerer
ungültiger Pfad abgelehnt. `Remove-Item Env:name` hingegen entfernt den
Eintrag tatsächlich. Ausschließlich in der autorisierten temporären
Scratch-Runner-Kopie wurden die Prozesseinträge korrekt entfernt und danach
ursprüngliche Werte wiederhergestellt sowie der veraltete E169-Logmatcher
auf die E235-Zeile und die zwei exakten neuen Asset-Hashes angepasst.
Original-`test_world.ps1` wurde unverändert aus dem passenden Quellstand
referenziert. Keine Produktiv-Guard-/Repo-Runner-Änderung, keine Annahme eines
Nutzerprofils, keine fremden Prozesse beendet. Frischer markierter Review-Root
mit getrennten A/B-Profilen; danach exakt das obige eine rendernde A/B-Paar.

**Prüfurteil:** E235-CORE ClearIceDay-Adapter in bodennaher echter
E226-Spielszene technisch und optisch nachgewiesen; E226-Gesamtbild und
E235-CORE weitere vorgeschriebene Integrationsprüfungen **offen**. Das
Studio-Team hat gesondert seine ursprünglichen [E235-Pass- und Übergangstests](../../../studio/e235/README.md)
dokumentiert. Nicht mit einem realen Kernspiel-Aufstieg verwechseln.
