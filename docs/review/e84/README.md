# E84 – Bevy-Spielprobe vor und nach visueller Nacharbeit

**Stand offen.** Frozen Iteration 2, 26.12.2026, RTX 2070 SUPER / Vulkan,
1600×900. Beide isolierten Läufe beendeten sich erfolgreich mit 35 bzw.
38 tatsächlichen GPU-Bildern. Die Ego-Probe verwendet normalen nativen
Space-/W-Tastendruck, die Partnerprobe synthetische Gästeaktionen über die
Host-Inbox (kein externer Rechner). Der Kauf erfolgte im normalen
autoritativen Shop-Pfad. Keine fremden Spielstände verwendet.

[Reale Bildfolge vor Verfeinerung](flight-before-refine.jpg): Start und
tatsächlicher Schub, danach schublose Gleitphase und Landung. Der
Rückenträger sitzt am bestehenden Winteranzug; die eigene Ansicht bleibt
ohne Rücken-/Düsenmodell. Die eigenen gepolsterten Hände reagieren
sichtbar auf Schub und die HUD-Anzeige zeigt den Verbrauch. Beim
synthetischen Gast bleibt der Rückenaufbau auch in der Gleitphase sichtbar,
aber die beiden Leuchten verschwinden sofort bei bestätigtem Schubende.
Die gelandete Figur hat keine alte Leuchte.

| Beobachtete Werte | Ego | synthetischer Partner |
|---|---:|---:|
| Anfangsreserve | 5,000 s | 5,000 s |
| Tiefste Reserve | 4,133 s | 4,333 s |
| Maximale Höhe | 7,733 m | 6,333 m |
| Schub am Ende | 0 | 0 |
| Reserve in letzter Bodenprobe | 4,353 s | 4,572 s |

Beide: bestätigte Zündung, sichtbare/abgerechnete Leistung, Ausschalten
in der Luft, Landung, Regeneration am Boden. Die bestehende integrierte
automatisierte Suite meldete die E83- und E84-Tests erfolgreich,
einschließlich der Audio-Request-Lebenszyklen. Kein fehlender SFX-Clip
im Spielprotokoll. Ton wurde nicht synchron aufgenommen oder als gehört
behauptet: Klangqualität aus der echten Mischung und Abbruch im realen
Sitz-/Verbindungswechsel bleiben daher offen.

Kritisches subjektives Urteil: In der ursprünglichen Bildfolge wirken
überlagerte blaue Kugeln wie einzelne Tropfen, der Reif wie weiße Punkte.
Daraufhin Commit adb1a85: zwei zusammenhängende, farb-/alpha-auslaufende
dekorative Schubmeshes pro Leuchtkörper statt drei Kugeln; weich
auslaufende radiale Reifkarten und vier gemeinsame Alpha-Abstufungen.
Dies ändert ausschließlich Darstellung. **Erneute GPU-Sichtprobe
erforderlich**, nicht als bestanden behauptet. Zweiter Rechner, reduzierter
Kamerabewegungsmodus und gleichzeitiger Ton im tatsächlichen Spiel
bleiben offen.


## Erneute tatsächliche Sichtprobe – vorhandener finaler Build 0.20.0

Am 26.12.2026 nach adb1a85 beide Flugfälle mit 1600×900 erneut im normalen
Spielpfad; beide Prozesse regulär beendet. [Vorher/Nachher und
Phasenbilder](flight-final-refine.jpg) zeigen die neue zusammenhängende
spitze cyanfarbene Leuchte an den dekorativen Auslässen statt einzelner
Tropfen. Die harten runden Frostpunkte sind verschwunden; die weiche
Bodenreaktion ist bei dieser Partnerentfernung allerdings sehr subtil.
Ego-Handreaktion, Schubanzeige, Gleitphase, Landung und 0 Restleistung
waren sichtbar bzw. im Hostprotokoll bestätigt. Keine Quellcodeänderung
für diese Nachprüfung.

Die tatsächlichen Werte wiederholen die vorherige Spielprobe: Ego
Reserve 5,0 → 4,133 s, Höhe maximal 7,733 m, anschließend 4,353 s
Bodenreserve in letzter Probe. Synthetischer Partner Reserve 5,0 →
4,333 s und maximale Höhe 6,333 m. Beide Zündung/Gleitphase/Landung
bestätigt.

**Restmangel sichtbar:** in den Partner-Schnappschüssen 104 und 112
fehlt die Leuchte trotz zeitgleichem protokolliertem Schubanteil 1,000;
bei Schnappschüssen 120 und 128 ist sie sichtbar. Unklar, ob
Sprung zwischen Screenshot und Update, Render-/Transparenzproblem
oder echte kurzzeitige Darstellungsunterbrechung; daher keine behauptete
durchgehend lückenlose Schubdarstellung. Nach bestätigtem Schubende
ist die Leuchte in Frame 160 und beim Bodenstand 280 tatsächlich aus.
Der tatsächliche Klang wurde nicht aufgenommen, weil andere Apps geöffnet
waren; kein globaler Audiozugriff. Weiter offen: gleichzeitiger Ton im
echten Mix, reduzierter Kameramodus, Sitzwechsel im endgültigen Render
und die externe Koop-Ansicht.

## Ursachenanalyse zur Erstzündungs-Lücke (nur lesend, Hypothese)

Im finalen Partnerlauf bestätigt das Hostlog die erste Zündung um
19:28:50.504 UTC. Bei Frame 96 (50.539), 104 (50.643) und 112 (50.757)
liegt weiterhin Schub 1,000 an; alle drei Bilder zeigen den zentral
sichtbaren Rucksack ohne Leuchte. Bei Frame 120 (50.852), 128 (50.959)
erscheinen beide Leuchten. Nach dem Ausschalten verschwinden sie
wieder. Dieselbe anfängliche Lücke ist auch in Iteration 2 mit der
vorherigen Kugelgeometrie zu sehen. Die sichtbaren Auslässe liegen
über der Fußhöhe; die Figur ist weder am Bildrand noch von Gelände
verdeckt. Eine normale Screenshot-/Update-Verschiebung um einen Frame
erklärt die beobachteten circa 0,25–0,35 s allein nicht.

Der Pfad in JetpackModelSet aktualisiert die Leistung aus dem Hostzustand.
create_plumes und show_plumes laufen danach in einer Kette. Es gibt
keine absichtliche Verzögerung: Leistung > 0 setzt die Sichtbarkeit
sofort auf Inherited. Alle Schubmeshes bleiben allerdings bis zur
ersten Zündung Hidden. Bevy 0.20.0 ordnet AlphaMode::Add der transparenten
Renderphase zu und spezialisiert die Render-Pipeline für sichtbare
Mesh-/Materialkombinationen. Daher ist eine verzögerte asynchrone
Erstkompilierung der Additive/Unlit-Pipeline die wahrscheinlichste,
aber **nicht nachgewiesene** Ursache; die frühere und die neue Geometrie
weisen dasselbe Muster auf.

Optionale nächste Prüfung (nach E91, getrennt vom Gameplay): PipelineCache
bzw. Render-Pipeline-Spezialisierung gezielt protokollieren und eine
zweite Zündung im selben Spielprozess mit der ersten vergleichen.
Falls bestätigt, kann eine einzige optisch unsichtbare, nicht
schattenwerfende Vorwärm-Instanz an der Spielkamera beim Rundenbeginn
die identische Mesh-/Material-Pipeline frühzeitig anfordern.
Gleiches Vertexlayout und AlphaMode::Add, identische Materialflags,
additiv schwarzes Material mit Nullalpha (oder rein degenerierte
Geometrie), ggf. NoFrustumCulling. Der Materialfarbwert ist in Bevy
ein Uniform und kein eigener StandardMaterialKey. Damit erscheint
keine fiktive Leuchte ohne bestätigten Schub. A/B-Spielprobe mit
Erstzündung und Prüfung des unsichtbaren Ruhezustands erforderlich,
bevor der Mangel geschlossen wird. Bei fehlender Bestätigung
Render-Extraktion und ViewVisibility getrennt instrumentieren;
keine Änderung an Spielphysik oder Netzzustand. Kein Code,
kein Build und keine zusätzliche GPU-Probe in dieser Diagnose.