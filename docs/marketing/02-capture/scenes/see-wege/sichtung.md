# Landschaftssichtung für E311

## Erste drei Anreisen

Die Vermessung erfolgt auf der aktiven Waldplanet-Oberfläche mit dem Solo-Feldbuch im Compact-Profil. Frischer Start, Seed 42, Radius 2.000 m, höchste gewählte Darstellungsstufe `high`, Wetter an, HUD aus. Die Aufnahmen zeigen eine unbeheizte Winterlandschaft. Die Filmregie gibt hier nur Blick und Bewegung vor. Kein Werkzeug ist aktiv.

| Lauf | Orientierung | Strecke laut Spiel | Ankunft bis Halt, aktiv | Entsprechende Bildnummern | Gespeicherte Stichproben |
| --- | --- | ---: | --- | --- | ---: |
| `see01` | `lake-walk`, Abend | 162,049 m | 1.089–1.389 | 1.141–1.441 | 93 |
| `wald01` | `lake-wood`, Abend | 44,053 m | 373–673 | 425–725 | 73 |
| `tal01` | `lake-ridge`, Tag | 76,082 m | 555–855 | 607–907 | 73 |

Jeweils 30 Spielbilder pro Sekunde, alle 30 Bilder ein PNG mit 1.152 × 648 Pixeln. Im externen Medienordner liegen die Quellen unter `captures/<Lauf>/f-XXXXXXX.png` und das Profil unter `captures/<Lauf>/take.json`. Die erste Probe ist jeweils Bild 120. Letzte Probe für `see01` ist Bild 2.880, für die beiden anderen Bild 2.280. Ankunfts- und Haltmarken liegen teilweise zwischen den gespeicherten Bildern.

Bei allen drei Läufen waren die Bildfolgen vollständig und alle 239 Dateien in der erwarteten Auflösung dekodierbar. Alle gespeicherten Bilder hatten einen passenden `CAMERA RECORD` mit der Differenz 52 zwischen Bildnummer und aktiver Bildnummer. Schnee und Verlauf waren dort geladen, die Fehlermarker aus, die bearbeitete Fläche jeweils null. Keine `LAKE BLOCK`-Meldung. Je eine Warnung zum fehlenden Gamepad-Mapping. Die Regie nutzt die Bewegungs- und Blickfelder des normalen Eingabewegs. Die Sichtprüfung betrifft einzelne Rohbilder und Übersichten. Diese Sekundenschritte sind kein Bewegungs- oder Tonnachweis für einen Master.

| Quelle | Kennung |
| --- | --- |
| Spielrevision | `546b4eb0593f4ee735841e65fee639b0b3eb05a2` |
| Build `tage`, SHA-256 | `73173ff60e49605f4126cf7340eb4f9057bdcd2d139741ce284a0a7ca5acd91a` |
| Assetmanifest `wald`, SHA-256 | `1473b75d03c9d85d50d945910c918cde19454b0ed9c8dda6c33eca9382046def` |

## Auswahl und Bildgestaltung

**Am Ufer.** Die nächstgelegene gemessene Pegelkante liegt 165,680 m vom Start entfernt. In `see01` bei 1.140, 1.290 und 1.440 bleibt eine dunkelbraune, rechtwinklig begrenzte Fläche sichtbar. Den Schwenk für ein Seemotiv ausschließen. Die zusätzliche Suche `lake-deep` setzt bei den echten Tiefen und Querprofilen der Spielwelt an.

**Am Waldrand.** Im Original `wald01` bei 330, 390, 540 und 690 öffnet sich rechts von einer hellen Birke die Sicht auf eine verschneite Nadelbaumgruppe. In [Birke](../see-birke/rail.tsv) bewegt sich die Kamera seitlich am Stamm vorbei. Der große Nadelbaum bleibt in der Bildmitte, der Strauch wandert nach links aus dem Bild. Für Hochformat komponiert.

**Im Dorf.** In `tal01` bei 660, 780 und 900 sind die Fassaden der Kräuter- und Fischerhütte sichtbar. Die Tagesaufnahme hat viel hellen Schnee im Vordergrund. [Heimkehr](../see-heimkehr/rail.tsv) konzentriert den Ausschnitt auf die beiden Häuser und öffnet ihn langsam über den Hang hinweg. Für Querformat komponiert. Die Abendstimmung dient als gesonderte Aufnahmevariante.

**Ein kleines Detail am Weg.** Auf der Anreise in `see01` bei 390, 420, 450 und 480 ragt ein heller Schirm aus dem Schnee. Aus den vier Blickrichtungen lässt sich seine ungefähre Lage im Startkoordinatensystem bestimmen. [Fund](../see-fund/rail.tsv) beginnt knapp über dem Boden und hebt den Blick zu zwei Tannen in den langen Abendschatten. Keine Aussage über Interaktion oder Sammelbarkeit.

Die drei Tabellen sind handgesetzte Filmkameras auf Grundlage der Rohbilder. Sie verändern weder Figur noch Beobachterposition. Sie setzen die normalen Eingabewege, die gleiche Bildrate und dieselbe Ausgangsszene voraus. Bei `Fund` bleibt die Spielfigur auf der Anreise. Die anderen beiden Einstellungen beginnen nach Ankunft. Die Kameraposition ist bei allen drei fest auf den Ursprung bezogen, `FOLLOW` bleibt ausgeschaltet. Diese Tabellen entstanden unabhängig vom allgemeinen [Vorlagenwerkzeug](tele.py).

| Tabelle | Gehmodus | Stimmung | Aktive Schlüssel | Erwartete Bilder bei +52 |
| --- | --- | --- | --- | --- |
| `see-birke` | `lake-wood` | `apricot-evening` | 418–633 | 470–685 |
| `see-heimkehr` | `lake-ridge` | `apricot-evening` | 600–815 | 652–867 |
| `see-fund` | `lake-walk` | `apricot-evening` | 387–597 | 439–649 |

Die Tabellen liefern noch keine veröffentlichungsreifen Motive. Für die spätere Auswahl die tatsächlichen Bilder, Bildnummern und Originaltabellen der jeweiligen Folgeaufnahme heranziehen.

## Filmkamera in der Vorschau

Jeweils `tage`, `apricot-evening`, 30 Spielbilder pro Sekunde, ein gespeichertes Bild je 15 Spielbilder. Alle 53 Stichproben der ersten drei Fahrten sind dekodierbar. Die Kopien von `rail.tsv` entsprechen jeweils der hier verlinkten Tabelle. Die Schwenks beruhen auf derselben realen Anreise wie oben. Bei `fund01` endet der Take bereits auf dem Weg zum See. Die Darstellung mit externer Kamera dokumentiert das Spielmotiv, keine im Spiel auswählbare Kamerafunktion.

| Lauf | Format | Einzelbild | Visuelles Urteil |
| --- | --- | --- | --- |
| `birke01` | 648 × 1.152 | 585 | Die Spitze der Tanne wird ab der zweiten Hälfte frei. Vor 490 dominiert der helle Stamm. Für die Bewegung den Übergang ab etwa 507 bis 614 bevorzugen. |
| `heimkehr01` | 1.152 × 648 | 735 | Warmes Fenster rechts, dunkler Holzgiebel links, dazwischen der vereiste Strauch. Bei 855 ist die Veranda sichtbar, der Strauch schon außerhalb des Bildes. 720–750 für die Galerie in hoher Auflösung prüfen. |
| `fund01` | 648 × 1.152 | 480 | Der schneebedeckte Pilz ist vor den langen Schatten gut erkennbar. Sein Umriss bleibt in 435–510 klar. Der spätere Blick zur Baumreihe verliert das Hauptmotiv. |

Die Standphasen vor und nach den Kameraschlüsseln enthalten identische Bilder. Bei `birke01` waren 16 der 18 PNG-Dateien verschieden, bei `heimkehr01` 16 von 19 und bei `fund01` alle 16. Die wiederholten Bilder liegen außerhalb der bewegten Abschnitte. Der Erstlauf des [vertikalen Giebelmotivs](../see-giebel/rail.tsv) folgt derselben Anreise wie `heimkehr01`, mit einer auf die Kräuterhütte gerichteten eigenen Kamerafahrt.

| Prüfbild | SHA-256 der PNG-Datei |
| --- | --- |
| `birke01/f-0000585.png` | `0d211b5a3ebbea390eae26900f685936ce692477c7b205b19c7bb5ed4da493e4` |
| `heimkehr01/f-0000735.png` | `b4001ce9d13d2fa076a09487487c436e994a610974dee930474655238f2dc784` |
| `fund01/f-0000480.png` | `0faf3653c65988ed5c86064b69d87a6ec3cd5eaf15e43ef6030c4e2c5e062c2b` |

## Zwei Formate für das Dorf

**Hochformat.** `giebel01` nutzt [Giebel](../see-giebel/rail.tsv), `lake-ridge` und `apricot-evening`. Alle 19 Stichproben von 630 bis 900 in Schritten zu 15 Bildern waren bei 648 × 1.152 Pixeln dekodierbar. Der helle Stamm gibt die Hütte frei, das runde Giebelfenster sitzt ungefähr auf halber Bildhöhe. Bei 720 sind Ast und Dach gut getrennt. Bei 825 ist die Veranda sichtbar, ein Ast ragt links bereits über die Dachkante. Der beabsichtigte Bewegungsabschnitt liegt zwischen 652 und 867. Noch kein Nachweis einer kontinuierlichen Schnittfassung.

**Querformat in 4K.** Für `heimkehr02` entsprechen die Kameraschlüssel [Heimkehr](../see-heimkehr/rail.tsv). Gleiche Spielrevision, gleicher Build und identische Ankunft wie bei `heimkehr01`. Alle elf Originale in 3.840 × 2.160 Pixeln zwischen 705 und 855 in 15er-Schritten sind vollständig, dekodierbar und voneinander verschieden. Die Bildauswahl beruht auf dem Vergleich aller elf Kompositionen und Detailausschnitten der Originale.

| Wahl | Original unter `captures/` | SHA-256 der PNG-Datei |
| --- | --- | --- |
| Dorf für E319 | `heimkehr02/f-0000750.png` | `1f16acb3bdd8628df6541f26541d97ad03665eed3d34316910a23d8d4f3c1c3d` |
| Zweite Wahl mit sichtbarer Veranda | `heimkehr02/f-0000840.png` | `dae2491b506e6eb44f01335bd2208de2daf7b83837672a191f1f1907d83ffbbe` |
| Hochformat-Vorschau | `giebel01/f-0000720.png` | `f54e6451a6dbf0bad4d9de9d4393a4dbbc3a8b073a3e9ba8cb1b85dcda31de68` |

Im Original 750 sind Busch und kleine Pilze klar getrennt. Das linke Fenster, der Eingang und die Kräuter sind besser sichtbar als in der engeren Vorauswahl 735. Die Kanten der vereisten Dächer und Holzstämme sind trotz des weichen Abendlichts erkennbar. Der nahe Hang verdeckt den unteren Teil des Eingangs. 840 gibt den Blick bis zur Veranda frei, die Häuser nehmen dabei weniger Platz ein.

## Durchgehende Hochformatquellen

Alle drei Aufnahmen laufen mit dem Build `tage` in 1.080 × 1.920 Pixeln und 30 Spielbildern pro Sekunde. Das Protokoll weist `apricot-evening`, das Compact-Soloprofil, Seed 42 und einen frischen Start aus. Die hinterlegten Kameratabellen gleichen den im Take gespeicherten Tabellen. Jede Bildnummer ist vorhanden, alle 490 PNG-Dateien lassen sich dekodieren. Innerhalb der jeweiligen Serie sind alle Dateien verschieden. Sichtprüfung anhand von Übersichten über die Sequenzen und Ausschnitten in Originalgröße. Eine vollständige Sicht- und Hörprüfung des montierten Films erfolgt gesondert.

| Lauf | PNG-Bereich einschließlich Endpunkte | Bilder | Empfehlung |
| --- | --- | ---: | --- |
| `giebel02` | 656–868 | 213 | 673–770 für die Öffnung zur Hütte, 796–850 für die Veranda. In 720 sitzt das runde Fenster frei unter dem Giebel. |
| `birke02` | 488–660 | 173 | 507–614 für den Übergang von der hellen Birke zur Tannenspitze. In 585 liegt das Blattwerk knapp außerhalb der Spitze. Die Kanten der vereisten Zweige zeigen im Original ein feines Raster. |
| `fund02` | 431–534 | 104 | 442–495 für das ruhige Detail. Spätestens nach 510 wandert der Pilz weit an den unteren Bildrand. |

Die Serienprüfsumme ist SHA-256 über die aneinandergehängten binären SHA-256-Werte der einzelnen PNG-Dateien in aufsteigender Nummernfolge. Pro Bild fließen 32 Bytes ein. Dateinamen und Dateien anderer Formate bleiben außen vor.

| Lauf | Serienprüfsumme |
| --- | --- |
| `giebel02` | `0cab286fc7849f665e928fa938768ea2ee753f1cedd1ed48905cf974da7dac58` |
| `birke02` | `39908594b83640b5a6502fa4800fc99c2fb548a28fb47e7c1066de4b5e62b1d0` |
| `fund02` | `8b4fc21a9cceaef1446dbcdcd70412911fd7b56775ad3a5b617990823035e344` |

## Größere Wasserfläche

Der zweite Lauf `see02` nutzt `lake-deep` und `clear-ice-day`. Build `korn`, SHA-256 `58265e77b64bb462a1e361e98c4b419a359e720eeb5e61b0f41513d7e99b08ee`, mit derselben Spielrevision und demselben Assetmanifest wie oben. Die zusätzliche Suche misst ein Ufer in 325,397 m Entfernung. Die vier Tiefenproben 12, 22, 32 und 42 m hinter der Pegelkante betragen 0,698, 2,107, 3,825 und 4,763 m.

Die Spielfigur geht laut Laufzeit 323,142 m und erreicht die trockene Stelle bei `ready=2167`. Das entspricht Bild 2.219. Der Schwenk endet bei 2.519. Die Aufnahme wurde nach der Ankunft regulär vor dem ursprünglichen Maximallimit beendet. Alle 133 Sekundenschritte von 120 bis 4.080 sind in 1.152 × 648 Pixeln dekodierbar. Der Vorbeigang direkt unter einem tiefen Ast bei 1.680 scheidet als Motiv aus.

- Bei 1.110 und 1.200 ist rechts hinter zwei Tannen Wasser erkennbar. [Bucht](../see-bucht/rail.tsv) nimmt diese Blickachse auf der Anreise auf.
- Bei 2.190, 2.340 und 2.460 zeigt die native Kamera die türkisfarbene Oberfläche, einen deutlich eckigen Uferverlauf und weit auseinanderstehende Bäume. [Woge](../see-woge/rail.tsv) richtet eine externe Filmkamera auf die vermessene Fläche jenseits der Uferkante. Die Figur bleibt an Land. Dieses Motiv weist weder Schwimmen noch eine frei steuerbare Flugkamera nach.

### Wasserproben

Alle nachfolgenden Perspektiven setzen am selben frischen Start wie `see02` an. Der private Nachweis enthält jeweils die tatsächlich geladene Kamera im Aufnahmeordner. Die Regie bewegt lediglich die Filmkamera.

| Lauf | PNG-Stichprobe | Urteil |
| --- | --- | --- |
| `bucht01` | 960–1.200, Schritt 15 | **Verwerfen.** Bei 1.065 und 1.080 gerät die Kamera in einen Ast. Die Wasserfläche erscheint im Abendlicht dunkel gestreift. [Die Tabelle](../see-bucht/rail.tsv) bleibt als Quelle des verworfenen Versuchs erhalten. |
| `see03` | 2.250–2.490, Schritt 15 | Die ruhige türkise Wasserfläche ist bei 2.295 klar sichtbar. Am Gegenhang stehen nur wenige Bäume. Bei 2.430 treten am Ufer die eckigen Konturen hervor. Wegen der großen leeren Fläche diese Perspektive für die Galerie zurückstellen. |

Beide Serien enthalten je 17 dekodierbare, unterschiedliche PNG-Dateien zu 1.152 × 648 Pixeln. Die technische Prüfung allein hätte die Verdeckung in `bucht01` nicht ausgeschlossen. Für die nächste Sichtung setzt [Weiher](../see-weiher/rail.tsv) tiefer zwischen den vermessenen Ufern an. Das Motiv zeigt den auf der Anreise sichtbaren Teich. Die Spielfigur setzt ihre Gehstrecke während der Aufnahme fort.

### Flaches Teichufer

Bei [Weiher](../see-weiher/rail.tsv) bleibt der Blick in `weiher01` frei. Am gegenüberliegenden Schneehang kommen zwischen 960 und 1.110 weitere Bäume hinzu. Für bewegte Bilder scheidet dieser Teil aus. Das Original `weiher01/f-0001140.png` zeigt den hellen Wassergrund und drei getrennte Tannengruppen. Links ist der stufige Uferverlauf auffällig. Bei 1.170 nimmt das Wasser etwas mehr Raum ein.

Sichtung aller 17 Bilder von 960 bis 1.200 in Schritten zu 15. Alle sind unterschiedlich und in 1.152 × 648 Pixeln dekodierbar. Serienprüfsumme `3f6a56ddc764da6495ad4a162832266b499cbf62eef87dbbf523f658d4fd8468`, Einzelbild 1.140 `ac2384bde25d7a1c5ecef1facc6a37866ba9f64341e4433c179b3568cc55eaec`. Die Kamera in [Nadeln](../see-nadeln/rail.tsv) fasst die linke Tanne im Hochformat, [Eisrand](../see-eisrand/rail.tsv) nimmt das Querformat etwas später und von tieferem Standpunkt aus auf.

## Wintersee und Ton

Die Spielwelt führt das Gewässer als `WaterKind::Lake`. [Das Gelände](../../../../../src/forest_planet/terrain.rs) gibt den festen Pegel vor. Die [optische Wasseroberfläche](../../../../../src/forest_planet/global_water.rs) im globalen Spiel und der [Shader](../../../../../assets/forest_preview/global_water.wesl) zeigen Tiefenfarbe und feine Wellen. Diese Darstellung reicht nicht aus, um eine aufgetaute Stelle oder eine tragende Eisdecke zu bestätigen.

In der frisch gestarteten Winterpartie ist die Frostmaske unverändert. Die [Umgebungsgeräusche](../../../../../examples/support/forest_session_audio.rs) messen für `released_riparian` die Freilegung auf nassem Untergrund an sieben Punkten um den bestätigten Hörer. Bei voller Froststärke beträgt der Anteil null. Auch die vom Spieler entfernte Filmkamera verschiebt diese Messstelle nicht. Für die unbeheizten Winteransichten deshalb Luft und Wind als klangliche Grundlage verwenden. Den Uferloop `audio/biomes/riparian_trickle.wav` hier weglassen. Siehe auch [E254](../../../../../docs/abnahme/E254.md) und [E290](../../../../../docs/abnahme/E290.md).

## Weiher im Hoch- und Querformat

Beide Gruppen stammen aus dem regulären Solostart `lake-deep`, Seed 42 mit `clear-ice-day`. Quelle, Assetmanifest und Build entsprechen `see02`. Die Kamerafahrten sind eigenständig für die jeweilige Bildform ausgelegt. Alle PNG-Nummern sind vorhanden. Sämtliche Bilder lassen sich dekodieren und innerhalb jeder Serie ist jede Datei unterschiedlich. Die verwendeten Kameratabellen entsprechen den archivierten Kopien.

| Lauf | Originale | Beurteilung |
| --- | --- | --- |
| [nadeln01](../see-nadeln/rail.tsv) | 196 Bilder in 1.080 × 1.920, jedes Bild 1.080–1.275 | Für den Schnitt 1.088–1.204 verwenden, 3,9 Sekunden bei 30 fps. Die verschneite Nadelbaumgruppe steht über einem hellen Wasserstreifen. Bei 1.208 kommen kleine Pflanzen hinzu. Bei 1.232 und 1.256 erscheinen weitere Bäume am rechten Rand. Diese Wechsel auslassen. |
| [eisrand01](../see-eisrand/rail.tsv) | 14 Bilder in 3.840 × 2.160, jedes 15. Bild 1.110–1.305 | Einzelbild 1.290 als Galeriemotiv. Die kleineren Bäume am Gegenhang geben dem Bild mehr Tiefe als in 1.185. Die stufige Kante links im Wasser und die teilweise überlappenden Baumkronen bleiben erkennbar. |

Zur Auswahl wurden Übersichten, Details im Original und die größten aufeinanderfolgenden Bildunterschiede gesichtet. Die Prüfsummen verwenden dasselbe Verfahren wie oben.

| Quelle | SHA-256 |
| --- | --- |
| Serie `nadeln01` | `b15dbb4e75499f5bd87975e579904a94beb754f524b79482b5c60c276ddf1efb` |
| `nadeln01/f-0001164.png` | `29e444b7f78910d6db4ec1008f37e165a1e2c021e8389aa155352c40ff435519` |
| Serie `eisrand01` | `2e86373ae023dfa7ba329e5d5b3052c1b08b58669f7f8818adcea8faff4f458e` |
| `eisrand01/f-0001290.png` | `04dbd263fd9cc396de764b1a0c7abbae5429e7bbb9714c187d471c216adb0565` |
