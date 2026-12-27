# E108 – finales Steam-/Runoff-A/B d0aaec9

**2/2 tatsächliche native Rückprüfungen technisch bestanden.**
Bevy-Build `d0aaec9`, SHA256
`0DAA50852E6FAF5DC5CF6FC8C4DDDF4EE5157CC5B906B188858E2E77A06BE5D3`,
Seed 42, 1280×720, passende eingefrorene Assets. Steam 420 Frames,
Runoff 240 Frames, getrennte isolierte Volumenrunden, beide
Exit 0, PNG-Integrität und vollständige Log-Audits. Der
integrierte Stand mit korrigierter Kartenbasis meldet 344
bestandene Tests, 0 Fehler, 9 ignoriert; darunter die
Regressionsprüfung, dass der untere Rand der Dampfkarte während
der gesamten sichtbaren Lebenszeit nicht unter die bestätigte
Kontaktoberfläche fällt. Keine Performance-/Tonmessung.
[Sanitierter tatsächlicher Audit](E108-d0aaec9/metrics.json).

## Gewöhnlicher heißer Trefferdampf

Gleicher tatsächlicher freigelegter Küstenaufbau wie
[b01475f](E108-native-b01475f.md): 176,5002 m³, 0,395 m
Flachwasser, 2,165 m tiefes Wasser, 1,377 m erhaltenes Randeis,
45 tatsächliche Wasser-Meshes. Gleiche echte Kamera/Ziel,
Werkzeugkauf und Beginn des normalen 2,4-s-Tool-Haltens erst
Frame 150 nach Publikation der tatsächlichen Wasserfläche.
**0,110759 m³** zusätzlicher tatsächlicher Abtrag bei gewöhnlicher
Spielwirkung und maximal **2 bestätigten Steam-Entities**.
Kein zusätzlicher Dev-Abtrag, keine Schmelz- oder Abrechnungsänderung.
Die geringe Differenz zum 0,112064-m³-Volumen des Vorgänger-
Laufs entspricht der laufzeitabhängigen tatsächlichen Anzahl
der festen Simulationsticks; die optische Änderung gibt kein
zusätzliches Geld oder zusätzliche Wärme.

Alle **13/13** im Wirkungsmoment tatsächlich beobachteten
Steam-Kartenmittelpunkte liegen im Kamera-Viewport (x586–590,
y234–286; 5,5364–5,7420 m Entfernung), autoritativer endlicher
Strahl jeweils `solid_before=None`. Die beobachtete y-Folge
verlagert sich tatsächlich nach oben. Der normale neue,
weiche helle Dampf ist in Frame 176–192 erkennbar, örtlich
begrenzt als kleine aufsteigende und verblassende Fahne an der
wirklichen Kontaktstelle, keine deckende Nebelwand.

[Unveränderte native Gesamtbilder A/B und beschriftete echte Ausschnitte](E108-d0aaec9/steam-ab.png).

Messung wie zuvor: fixe 108×112 Pixel Region x535..642,
y220..331, pro Lauf eigene unveränderte Referenz Frame 144
vor normalem Wärmestart. Positive sRGB-Luminanzdifferenz
0,2126 R + 0,7152 G + 0,0722 B.

| Frame | zuvor max. +Luma | jetzt | zuvor Pixel >+6 | jetzt |
|---:|---:|---:|---:|---:|
| 152 | 1,00 | 1,00 | 0 | 0 |
| 160 | 1,79 | 1,79 | 0 | 0 |
| 168 | 5,77 | 2,72 | 0 | 0 |
| 176 | 9,34 | 16,19 | 120 | 672 |
| 184 | 10,34 | 15,55 | 327 | 945 |
| 192 | 8,21 | 11,91 | 374 | 991 |
| 200 | 6,35 | 8,00 | 52 | 344 |
| 208 | 6,49 | 5,72 | 1 | 0 |

Jeweils 12.096 Pixel im ROI. Die positive Bildänderung ist
im relevanten Aufstiegsabschnitt jetzt 2,65–5,60-mal flächiger
als vorher. Der erste Moment bleibt absichtlich bzw.
tatsächlich sehr schwach (bis Frame 168), spätestens in
Frame 176 ist die dezente aufsteigende Fahne im Vollbild
erkennbar. Wasserwellen, reale minimale Abtragsänderungen,
variierende Fixed-/Render-Taktung und die E99-Geometrie-
Nacharbeit können einzelne Pixel beeinflussen; die Differenz
ist **kein isolierter Partikel-Pixelbeweis**. Sichturteil
aus der realen Bildfolge zusammen mit dem tatsächlichen
Projektionsnachweis: positiv für einen einfachen örtlichen
Dampf-Effekt. Nicht als ununterbrochener kräftiger Dampfstrahl
oder vollständige subjektive Spielbewertung ausgeben.

## Separater bestätigter Ablauf nach derselben Kartenbasis-Korrektur

Gleiche tatsächliche vorherige isolierte Ring-Freilegung,
beschleunigter Testimpuls ausdrücklich nur für den Ablauf-
Nachweis: normaler Abtrags-/Beleg-/Bestätigungspfad,
0,017625 m³ zusätzliche tatsächlich entfernte Menge,
Beleg Nr. 2, zwei bestätigte Kontaktproben, Restinsel 0 m,
genau ein Dampf- und ein Ablauf-Entity, 15 Wasser-Meshes.
In den tatsächlichen Frames 128 und 144 sieht man weiche
helle aufsteigende Dampffahne und kleine cyanfarbene Spur
auf geprüft freiem Grund. Keine neue hydrologische Simulation
oder Wasser-Kollision. [Echte Runoff-Bilder](E108-d0aaec9/runoff.png).
Der Betrag stimmt exakt mit b5208d7 überein.

Die E108-spezifische lokale Wasserabdeckung, Lichtunterschiede,
tatsächliche Luft-/Bodenperspektive, Unterwasser/Rückkehr ans
Ufer, bestätigter normaler Dampf und kurze Ablaufspur sind
damit in echten Spielbildern und Prüfprotokollen nachgewiesen.
Vorherige Wasser-/Unterwasser-Belege
[b5208d7](E108-native-b5208d7.md) und
[b01475f](E108-native-b01475f.md) bleiben separat nachvollziehbar.
Abhängigkeit E107 und verbleibende E99-Geländefragen entscheidet
der Hauptagent im Ticketgraph.
