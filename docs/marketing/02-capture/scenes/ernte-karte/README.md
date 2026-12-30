# Feldkarte für die erste bezahlte Karriere

Die [maßstäbliche Skizze](felder.svg) dient ausschließlich der Kameraplanung. Sie zeigt die realen Straßenknoten, Geländeabschnitte und die beabsichtigte Bewegung. Eine schneefreie Spielfläche, Geld oder ein Auftrag sind erst mit Messwerten und Bildbelegen der betreffenden Aufnahme bestätigt.

![Dorf, zwei Laufwege und Detail der geplanten Bodenberührung](felder.svg)

## Karte nachrechnen

Im Marketing-Arbeitsbaum genügt Python 3.11 mit der Standardbibliothek. Die erste Zeile prüft die eingecheckte Zeichnung. Die zweite erzeugt sie nach einer Änderung der Wegtabellen neu.

```powershell
python -B docs/marketing/02-capture/scenes/ernte-karte/karte.py
python -B docs/marketing/02-capture/scenes/ernte-karte/karte.py --render
```

[karte.py](karte.py) liest die beiden benachbarten Tabellen [Hain](../ernte-hain/controls.tsv) und [Tal](../ernte-tal/controls.tsv). Es benötigt weder einen Spielprozess noch einen Speicherstand. Es zeichnet die Sollbewegung ohne Kollisionen. Links und rechts beziehen sich auf die Blickrichtung beim Einstieg. +Z zeigt zum Dorf und +X nach rechts.

### Messgrundlage

- Für diese Industrieaufnahmen gilt `cb18269055c43aba87b0616dcf756e516700c02a`. Die [gesonderte Aufnahmebeschreibung](../../director/industry/earn/aufnahme.md) benennt die Grenzen dieses früher integrierten Solostands. Das normale Feldbuch nutzt Seed 42 mit R = 2.000 m. In `examples/support/forest_session_product.rs` bestimmt `world_source` die erste angeschlossene Straße und den Start genau 10 m vom Dorf entfernt.
- Die erste Straße in `eisern09` hat die ID 1275605287265 und verläuft vom Heimatknoten 353 zu 297. `src/forest_planet/layout.rs` liefert die Knotenjitter über `Grid::new`, `mix`, `rand01`, `center_coord` und `face_dir`. Die berechneten 37,743719 m stimmen mit dem Logwert 37,744 m überein. Die in `hof04` beobachtete Richtung des Heimatortes stimmt mit dem berechneten Vektor (0,759671662, −0,280244764, −0,586823516) überein.
- `src/forest_planet/streaming.rs` legt 56 × 56 Felder pro Würfelseite und 32 Unterteilungen pro naher Achse fest. `src/forest_planet/preview_streaming_mesh.rs` erzeugt in `build_topology` zunächst die inneren 30 × 30 Vierecke mit je zwei Dreiecken. Die Nummern ab 1800 gehören zur Übergangskante. Die Skizze rechnet diesen Randstreifen bewusst nicht als Innenraster.
- `examples/forest_planet_global_play.rs` priorisiert in `build_snow_candidate` die zuvor exakt dargestellten Teilflächen und den realen Bodentreffer. `src/forest_planet/global_frost_render.rs` begrenzt die Verfeinerung unter anderem auf 65.536 Rasterzellen pro Versuch und 262.144 Zellen je Feldaufbau. Je nach tatsächlichem Bedarf ist die Anzahl erfolgreicher Verfeinerungen unterschiedlich. Die vier aktiven Dreiecke stammen aus den unten genannten Beobachtungen.
- [rail.rs](../../director/rail.rs) misst Gebäudeursprünge und Fußpositionen auf der tatsächlichen Geländehöhe. Für die Karte werden die Blickachsen auf den Nennradius projiziert. Im Beispiel beträgt die Abweichung zur realen Fußposition einige Zentimeter. Hauspunkte bezeichnen die jeweiligen Ursprünge. Ihre Kollisionshüllen und die Streckenfreigabe prüft das Spiel. `hof04` Variante 4 beobachtete die beiden kleinen Standorte bei (2,72 / 45,01) und (−2,32 / 40,71) im selben Kartenbezug. Die beiden Ernterouten enden unter +19 m vor diesen unberührten Arbeitsflächen. `EARN SURVEY` belegt ausschließlich die Ortsprüfung.

### Beobachtete Grenzen

In `eisern01` verlor der Schneeaufbau am Rand von Feld 297 die zuvor exakte Teilfläche 2019. In `eisern04` ging Teilfläche 215 aus der Gruppe 212 bis 215 in Feld 353 verloren. Die visuelle Schutzprüfung beendete beide Aufnahmen. Das Produktionsverhalten bleibt unverändert. Eine Auszahlung allein reicht als sichtbarer Frühlingsbeleg nicht aus.

Für eine Nahaufnahme zielt [Keim](../ernte-keim/) als erste Wärmeanwendung auf die Mitte des Inkreises von Dreieck 1283 im Nachbarfeld 297. Der Abstand zur nächsten eigenen Dreieckskante beträgt rund 40 cm. Dieses Ziel liegt abseits des Straßenbelags. Ausgangspunkt ist eine Kopie von `first02` im regulären Compact-Solo auf `546b4eb0`. Die Industrie- und Compact-Profile bleiben vollständig getrennt.

## Bestätigte Karriere

Die Feldbuchkette wurde anhand von `captures/<Aufnahme>/take.json` geprüft. Die sechs Übergänge stimmen jeweils in `checkpoint_sha256` und `source_sha256` überein. Private Dateien und Zugangsdaten bleiben außerhalb der Dokumentation.

| Aufnahme | Herkunft | Ergebnis |
| --- | --- | --- |
| eisern02 | Neuer Solo-Spielstand | Feuerstock |
| eisern03 | eisern02 | Feuerzeug, 4,594175 m² Gesamtfläche |
| eisern07 | eisern03 | 12,918988 m² und 10,218988 Guthaben |
| eisern08 | eisern07 | Sturmfeuerzeug regulär für 9 gekauft, 1,218988 übrig |
| eisern09 | eisern08 | 41,763769 m² und 30,063769 Guthaben |
| eisern10 | eisern09 | Bunsenbrenner regulär für 27 gekauft, 3,063769 übrig |
| eisern11 | eisern10 | 116,704249 m² und 78,004249 Guthaben |

Die getrennten Belege von `eisern08` bis `eisern11` verwenden den externen, verifizierten Aufnahmebuild `hofbau`. `$film` zeigt auf den externen Stamm mit dem verifizierten Spielbuild und seiner Assetbank. Die Aufnahmeordner müssen jeweils neu sein. Die Referenznamen gelten für bereits vorhandene Kopien. Für eine Wiederholung die Ausgabe umbenennen und in der Folgestufe genau diese Kopie referenzieren.

```powershell
$start = "docs/marketing/02-capture/launch.py"
python $start nachkauf --root $film --exe hofbau --industry --mode earn --slot-copy eisern07 --fps 30 --resolution 1080 1920 --frames 52 360 1 --max 390 --setting BUY_LIMIT 3 --setting REVIEW_S 2.45 --save-hold
python $start nachfahrt --root $film --exe hofbau --industry --mode earn --slot-copy nachkauf --fps 5 --resolution 960 540 --frames 60 2100 100 --max 2150 --setting EARN_ROUTE road --setting BUY_LIMIT 3 --setting REVIEW_S 0.6 --setting ROAD_HOME_M 25 --setting EARN_TARGET 30 --save-hold
```

Bei `eisern09` lautet die Endprüfung `EARN HOLD clock=755 frame=2304 source=2524`. Letzte Speichermessung bei 753 mit 3.774 gemischten Kacheln und 966.144 Bytes. SHA-256 des dazu erstellten Spielstands `d6fdb9a630e4591481ed0d1d425a694e6de8aec268be43d530b9add6aba3526d`. SHA-256 des externen Belegprotokolls `logs/eisern09.log` ist `c98a22f4d93d9e241d0ead7c28c69981d9e8cd2631adde08e4d2659e4eafc624`.

Bei `eisern10` hat `EARN PURCHASE clock=312` den Besitz und die Aktivierung von Stufe 4 bestätigt. Die Fläche blieb beim Kauf unverändert. SHA-256 des anschließenden Spielstands `3f2d5dbf15929a17dfa6a0507edc2d7214659e034bcd255c3aeae1d73d9709d1`. Das Protokoll `logs/eisern10.log` hat die Prüfsumme `cc4dcebf40f85b1ff5097101909772ad6174af26e816a6c43ba3727bbbf0ea8c`.

Die Anschlussfahrt `eisern11` nutzt dieselben Straßeneinstellungen wie `eisern09` mit `--setting BUY_LIMIT 4 --setting EARN_TARGET 78 --frames 60 2900 100 --max 2950` und dem Quellstand `eisern10`. `EARN HOLD clock=853 frame=3455 source=4026` bestätigt das Ergebnis. Der Spielstand hat die SHA-256-Prüfsumme `3b59185bff6e873e647da4a87073fdc92157123fabc7ec35c8ca852f74370f6b`. Prüfsumme von `logs/eisern11.log` ist `d9e0d21d0cca5680cd7aa84a48ff69ff1337c7d37ec7af9a5864fcd703059871`. Die [Anfahrt zur nächsten Stufe](../ernte-fuenf/) enthält die 17 überprüften Straßen und die gemessenen Kosten.

## Getrennte Reservewege

Beide Tabellen benutzen normale Laufrichtungen, Blickwinkel und gehaltene Wärme. Nach der letzten Bewegung behält die Regie das bereits bezahlte Werkzeug und fordert einen regulären Speichervorgang an. Kein Mindestbetrag erzwingt anschließend einen ungewollten Fußweg. Die folgenden Grenzen sind Planungswerte. Ein Kauf erfordert anschließend eine eigene Quittung.

- **Hain** beginnt mit dem Sturmfeuerzeug von `eisern08`. Geduckt führen 26 Bahnen im Abstand von 28 cm am Dorf vorbei. Höhe und Breite des geplanten Bewegungsbereichs betragen 8,03 und 7 m.
- **Tal** beginnt erst mit einem bezahlten Bunsenbrenner auf einer Kopie der Straßenfahrt. Aufrecht folgen 26 kurze und 17 lange Bahnen. Die Wege überschneiden sich mit Hain. Daher bleiben die beiden Alternativen unabhängig.

```powershell
$scenes = "docs/marketing/02-capture/scenes"
python $start hain --root $film --exe hofbau --industry --mode earn --fps 5 --slot-copy eisern08 --recipe "$scenes/ernte-hain" --setting CROUCH 1 --setting APPROACH 805 --setting BUY_LIMIT 3 --frames 60 895 120 --max 1060 --save-hold
python $start brenner --root $film --exe hofbau --industry --mode earn --fps 30 --slot-copy eisern09 --resolution 1080 1920 --mood apricot-evening --setting APPROACH 78 --setting BUY_LIMIT 4 --setting REVIEW_S 2.45 --frames 60 396 1 --max 610 --save-hold
python $start tal --root $film --exe hofbau --industry --mode earn --fps 5 --slot-copy brenner --recipe "$scenes/ernte-tal" --setting CROUCH 0 --setting APPROACH 1080 --setting BUY_LIMIT 4 --frames 60 1160 90 --max 1320 --save-hold
```

Vor jedem Anschluss die tatsächliche Identität und Spielstufe des Quellstands prüfen. Ein `CAMERA BLOCK` oder ein ausbleibender Nachweis der Speicherung sperrt die betreffende Fortsetzung.
