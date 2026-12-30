# Über die bereits bearbeiteten Straßen

Die [Eingaben](controls.tsv) führen den Spieler bei fünf Simulationsbildern pro Sekunde im regulären Sprint vom Dorf über die 17 in `eisern11` befahrenen Straßen. Die Strecke endet nach 729,724 m. In 617 bewegten Bildern bleibt die Wärme ausgeschaltet. Fünf weitere Bilder dienen zum Anhalten. Anschließend sucht die [Straßenregie](../../director/industry/earn/road.rs) von der tatsächlich erreichten Position aus das nächste Ziel. Kollisionen, Bewegungstempo und die bezahlte Auftauung bleiben vollständig beim Spiel.

## Reproduktion

Aus dem externen Lauf `eisern11` rekonstruiert [anschluss.py](../ernte-karte/anschluss.py) die bestätigten Straßen und überprüft das reguläre Speichern. Es liest das Protokoll und das Manifest. [weg.tsv](weg.tsv) enthält nur Straßenkennungen, Richtung, gemessene Länge und den tatsächlich geplanten Teilweg der letzten Straße. Nach der Prüfung der Straßenlängen berechnet [anlauf.py](../ernte-karte/anlauf.py) die nötigen Laufrichtungen relativ zur auf der Kugel mitgeführten Blickrichtung. Das Skript startet kein Spiel. Die Option `--print` gibt die Tabelle aus. Ohne diese Option prüft es die vorhandenen Eingaben.

```powershell
$scenes = "docs/marketing/02-capture/scenes"
python -B "$scenes/ernte-karte/anschluss.py" $film eisern11 --check "$scenes/ernte-fuenf/weg.tsv"
python -B "$scenes/ernte-karte/anlauf.py" "$scenes/ernte-fuenf/weg.tsv"
```

Der [Starter](../../launch.py) benötigt den externen Stamm `$film` mit dem verifizierten Industriestand und eine frische Kopie des **bereits bezahlten** Unkrautbrenners. Das Ziel 228 bezeichnet den Spielkontostand für den folgenden Kauf. Die Stufe ist vor dem Anschluss mit `EARN PURCHASE` zu prüfen. Bei `eisern12` bestätigt Bild 317 den Kauf für 75 und die aktive Stufe 5. Die Fläche blieb bei 116,704249 m² und das verfügbare Guthaben bei 3,004249. Nach der regulären Speicherung hat diese Kopie die SHA-256-Prüfsumme `a1d4715d23714198a612128a91690bd71b28b2f91994871075cf5f7703458253`.

```powershell
$unkraut = "eisern12"
python docs/marketing/02-capture/launch.py strecke5 --root $film --exe hofbau --industry --slot-copy $unkraut --mode earn --fps 5 --resolution 960 540 --recipe "$scenes/ernte-fuenf" --setting CROUCH 0 --setting APPROACH 622 --setting EARN_ROUTE road --setting ROAD_HOME_M 25 --setting BUY_LIMIT 5 --setting EARN_TARGET 228 --setting REVIEW_S 0.6 --frames 60 2900 100 --max 3200 --save-hold --timeout 2000
```

Der vorgelagerte Einkauf mit `--slot-copy eisern11` nutzt `--mode earn --fps 30 --resolution 1080 1920 --setting APPROACH 78 --setting BUY_LIMIT 5 --setting REVIEW_S 2.45 --frames 60 396 1 --max 610 --save-frame 396 --save-hold`. `eisern12` enthält die normale Feldbuchbestellung bei Bild 243, die Bestätigung bei Bild 317 und den regulären Speicherbeleg bei Bild 408. Das Originalprotokoll `logs/eisern12.log` hat den SHA-256-Wert `82c63b592e1f7ce432acc28130fd35afc1e96e7f385f28648022d53e34468390`.

## Fahrtnachweis der Stufe 5

Die Aufnahme `eisern13` bestätigte die vorausberechnete Übergabe in Dateibild 675. Bis dahin blieben alle 116,704249 m² und die Quellnummer 4026 unverändert. Die erste aktiv bearbeitete Straße trug die Kennung 71146133274862 in Rückrichtung. Das tatsächliche Ende der bezahlten Arbeit lag bei `EARN HOLD clock=1619 frame=5380 source=5827`. Zu diesem Zeitpunkt standen 341,828891 m², 113,71 Ausgaben und 228,128891 Guthaben im Feldbuch. 1.801 bestätigte Änderungen hatten somit 225,124642 m² neue Fläche freigelegt. Bild 1633 bestätigt das reguläre Speichern.

| Messung | Ergebnis |
| --- | ---: |
| Gesamtlauf mit Start und Feldbuch | 433,230 s |
| Anfahrt zwischen Bild 100 und 600 | 62,423 s Wandzeit und 0 m² neue Fläche |
| Arbeit zwischen Bild 700 und 1600 | 327,478 s Wandzeit für 212,374663 m² |
| Flächenzuwachs je Sekunde im Spiel während dieses Ausschnitts | 1,180 m² |
| Flächenzuwachs je Sekunde Wandzeit während dieses Ausschnitts | 0,649 m² |
| Gemischte Kacheln in Bild 675 und 1600 | 9.395 und 18.210 |
| Zusätzliche Mischkacheln pro neuem Quadratmeter zwischen diesen Messpunkten | 40,44 |

Zwischen den beiden Speichermessungen nahm die Fläche um 217,999652 m² zu. Die letzte Speichermessung lag vor dem Ende der Aufnahme. Dort waren 4.661.760 gemischte Bytes und 2.760 freie Folgen bestätigt. Bei unveränderter Dichte ergäben sich für das angestrebte Guthaben auf Stufe 7 hochgerechnet rund 99.243 Mischkacheln bei 1.500 und 159.897 bei 3.000. Die folgenden Stufen haben andere Wirkbreiten und erfordern eigene Messungen.

Das Protokoll `logs/eisern13.log` hat die SHA-256-Prüfsumme `059f0838ce9d5ce15a788dba0d545a15f26584de408b0759296ba225168175ba`. Das gespeicherte Feldbuch hat die Prüfsumme `68caaf2326816cef64336038aaf191610932cdb57386c7aacbb7390f1e5c5cc2`. Die [Anfahrt zur sechsten Stufe](../ernte-sechs/) setzt erst nach ihrem regulären Kauf an.

## Aufwand und Grenzen im Industrieprofil

**Messung auf cb182690.** Der gesamte Lauf `eisern11` dauerte einschließlich Start und Feldbuch 221,697 s. Er brachte mit dem Bunsenbrenner 74,940480 m² neue Fläche und endete bei 78,004249 Guthaben. Zwischen den Dateibildern 300 und 800 kamen 66,799753 m² in 100 s Spielzeit und 161,351 s Wandzeit hinzu. Das ergibt 66,8 % der Nennleistung und 0,323 s Wandzeit je Simulationsbild. Die vorherige, überwiegend durchfahrene Strecke zwischen 100 und 300 benötigte 0,139 s je Bild. Grundlage sind `CAMERA RECORD`, die UTC-Schreibzeiten der Originalbilder und `wall_s` im externen Manifest.

| Geplante Etappe | Guthaben am Ziel | Ideale Kontaktzeit | Grobe Wandzeit mit erneutem Anlauf |
| --- | ---: | ---: | ---: |
| 5 · Unkrautbrenner | 228 | 90 s | 6 bis 9 min |
| 6 · Doppelbrenner | 503 | 100 s | 7 bis 11 min |
| 7 · Flammenwerfer | 1.503 | 150 s | 11 bis 16 min |
| 7 · Weitere Fläche mit demselben Werkzeug | 3.003 | 150 s | 13 bis 18 min |

Die Prognose nimmt 35 bis 67 % Nutzanteil, die gemessenen Kosten je Bild, 30 s Start- und Speicheraufwand je Lauf und angenommene Anfahrten von 622, 1.134, 1.703 und 2.693 Bildern an. Die getrennten Kaufaufnahmen kommen hinzu. Breite Wirkflächen, dicht befahrene Abschnitte, längere Anfahrten und Rechenlast beim Wiederladen können die Spannen überschreiten. Die Werte sind Planungsannahmen bis zu den eigenen Messungen der jeweiligen Stufe.

Für Compact Extended Solo begrenzt `src/forest_planet/global_compact_extended_checkpoint.rs` den Frostzustand auf 200.000 gemischte Kacheln, 50 MiB gemischte Daten und 1.000.000 zusammenhängende Folgen freier Kacheln. Bei 256 Bytes je Kachel greift die Kachelzahl zuerst. Der Frostblock nach `compact_frost_codec.rs` hat 40 + 265 × Mischkacheln + 9 × freie Folgen Bytes und höchstens 64 MiB. Die gesonderten 125.000 Mischkacheln in `global_story_wire.rs` gelten für den optionalen Netzwerktransport.

Die letzte Messung vor dem Speichern in `eisern11` lag bei 9.351 Mischkacheln und 317 freien Folgen für 116,104252 m². Bei den Kaufpreisen aus `assets/balancing.toml` erfordert Stufe 7 mit 1.500 bzw. 3.000 Guthaben eine Gesamtfläche von 2.338,70 bzw. 3.838,70 m². Für eine Planungsreserve von 20.000 Kacheln dürfen ab diesem Messpunkt im Mittel etwa 76,78 bzw. 45,84 zusätzliche Mischkacheln pro neuem Quadratmeter entstehen. Stufe 8 erfordert für dasselbe Guthaben weitere 1.200 m². Für die Roboter ist deshalb zunächst Stufe 7 vorgesehen.

Nach jeweils 30 bis 60 m² frischer Fläche die Differenzen von `mixed_tiles` und `m2` vergleichen. Bei hohem Zuwachs einen früheren regulären Speicherpunkt auf dem vorherigen Stand planen. Die Steuerung kann eine unzulässige Kontur, eine abgelehnte Speicherung oder einen blockierten Auftrag nicht übergehen. Den regulären Stand für den Einzelkauf getrennt erhalten und für den späteren Doppelauftrag von seiner ungekauften Kopie aus weiterarbeiten. Die Standortprüfung allein gibt weder Kauf noch Arbeit frei.
