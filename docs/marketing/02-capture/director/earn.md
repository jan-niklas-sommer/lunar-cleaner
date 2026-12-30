# E311 · Echte Käufe und Arbeit im Solo

Die Regie in [earn.rs](earn.rs) läuft im separaten Aufnahmebuild von `forest_planet_global_play`. Sie reicht ausschließlich lokale Bewegungs-, Blick- und Wärmeeingaben, Aktivierungen im Feldbuch und für Fahrzeuge Tastaturereignisse ein. Der Spielcode bestimmt Treffer, Vergütung, Besitz, Preise, Reichweite, Baugenehmigung, Strom und Arbeit. Die Regie schreibt weder Spielstände noch Konten, Platzierungen oder Aufträge. Sie schaltet sich bei Sandbox, anderen Rollen, Fehlern oder fehlender Szenenbereitschaft aus.

## Reproduzieren

Das [Aufnahmeskript](../launch.py) erwartet ein eigenes Verzeichnis pro Take und trennt die privaten Filmspielstände von den Medien. Jeder Aufruf braucht einen neuen Take-Namen. Das folgende Beispiel setzt eine bereits geprüfte Aufnahme-EXE namens `check` und die zugehörigen externen Assetbanken voraus. Der Wert von `$film` ist der Pfad des externen Filmordners.

```powershell
python docs/marketing/02-capture/launch.py atem01 --root $film --exe check --mode earn --compact --fps 8 --resolution 1280 720 --frames 60 800 8 --setting BUY_LIMIT 1
```

Der erste Lauf prüft den Weg vom Atem zum Feuerstock. Für einen tatsächlichen Schnitt die Zeitfenster der Käufe neu mit 30 Bildern pro Sekunde und `--frames ERSTES LETZTES 1` aufnehmen. Die Bildnummern sind vom jeweiligen Lauf abhängig. Mit dem HUD filmen, wenn das Bild den Kauf oder die Fläche belegen soll. Nur das echte Menü und die native Anzeige eignen sich als Beleg. Für die Schlussabnahme gehören Rohbilder, Protokoll, Metadaten und die Ausgabe der Sichtprüfung zusammen.

| Parameter für `--setting` | Wirkung |
| --- | --- |
| `BUY_LIMIT 1` | Nach dem ersten zusätzlich gekauften Werkzeug halten. Auch die Indizes 0 bis 9 und die jeweiligen Werkzeug-IDs sind zulässig. |
| `BUY_LIMIT lava_gun` | Alle direkten Werkzeuge in Reihenfolge kaufen und nach der Lava-Gun halten. |
| `EARN_TARGET 20001` | Nach dem letzten gewählten Werkzeug weiter auftauen, bis das echte Restguthaben mindestens diesen Wert erreicht. |
| `REVIEW_S 1.2` | Kaufseite und Quittung jeweils etwa 1,2 Sekunden stehen lassen. Standard sind 0,82 Sekunden. |
| `EARN_ROUTE road` | Im Modus `earn` über die Straßen des geladenen Planeten laufen. Ohne Einstellung oder mit `free` bleibt die bisherige freie Route aktiv. |
| `ROAD_HOME_M 55` | Beim Straßenlauf ohne Wärme gehen, solange das Zentrum des Heimatdorfes weniger als 55 m entfernt ist. |
| `ROAD_SKIP_M 90` | Beim Straßenlauf zunächst 90 m regulär zurücklegen. Die Fassung ohne Einstellung hat keine zusätzliche Anlaufstrecke. |
| `FLEET_LIMIT 3` | Fahrzeugstufen bis zum Unimog durchgehen. Zulässig sind 1 bis 5. |
| `ROBOT_SHOT work` | Beim Arbeitsfeld stehen bleiben. Ohne diese Einstellung versucht der Spieler nach dem Start beider Aufträge, das Dorf zu Fuß zu erreichen. |

Ohne `BUY_LIMIT` und `EARN_TARGET` ist das Ziel Lava-Gun und 20.001 Restguthaben. Ein gesetztes `BUY_LIMIT` ohne `EARN_TARGET` bedeutet Halt beim gewählten Werkzeug. `EARN HOLD` beendet nur die Eingabefolge. Speichern und Beenden übernimmt die [gemeinsame Aufnahmeregie](mod.rs) auf getrennte Anforderung. Vor einer Fortsetzung muss der erfolgreiche Speichervorgang belegt sein. Einen neuen Take mit `--slot-copy <Take-Name>` aus demselben Profil, derselben Welt und demselben Assetstand starten. Kein Umbenennen oder Übertragen zwischen Profilen.

## Zusätzliche Route über die Dorfstraßen

[road.rs](earn/road.rs) liest die geladenen Straßenabschnitte und folgt zunächst dem nächsten Weg aus dem Heimatdorf. An Kreuzungen bevorzugt die Figur bisher unbegangene Abschnitte. Sie bewegt sich ausschließlich durch die normale Blick- und Gehsteuerung. Ein blockierter Weg löst einen kurzen Ausweichversuch aus. Im Nahbereich der Heimat, bei Stillstand und an Übergängen hält die Figur das Werkzeug in der Hand und lässt die Wärmetaste los. Sämtliche Meterangaben für `ROAD_HOME_M` und `ROAD_SKIP_M` beziehen sich auf die Aufnahmebewegung und dürfen zwischen 0 und 5.000 liegen.

Die Auswahl reagiert auf die dokumentierten Abbrüche der Darstellung. `first03.log` nennt die verlorenen Dreiecke 272 und 273 in Chunk 353. In `first04.log` fehlt Dreieck 604 in Chunk 297. Im bezahlten Sololauf `eisern01.log` fehlt dort das Randdreieck 2019. Die genaue interne Budgetursache ist offen. Die Eingaberegie lässt deshalb Abstand zu den Grenzen der sichtbaren Schneeabschnitte und zu den vom Spiel bereits fein aufgelösten Dreiecken. Dafür liest sie `GlobeSnow`, die reale Werkzeugreichweite und die momentan geladene Geländegeometrie. Sie greift weder in Auflösung und Budgets noch in die Fehlerbehandlung ein.

`EARN ROAD_LEG` nennt den echten Straßenabschnitt. `EARN ROAD` protokolliert die tatsächlich zurückgelegte Strecke, die bestätigten Kontowerte und die Entscheidung für die Wärmetaste. `gate=ready` ist nur eine erwartete freie Zielstelle. Allein `BILL` und die echten Kaufquittungen belegen Ertrag und Besitz. `gate=edge`, `old` oder `stream` bedeuten einen freiwilligen Abschnitt ohne Wärmeeingabe. `EARN ROAD_AVOID` nennt ein Ausweichmanöver, `EARN ROAD_WAIT` einen nicht verfügbaren Eingabeschritt. Der Aufnahmelauf endet weiterhin bei einer echten Sperre oder zum gewählten Kaufziel.

Die älteren Aufnahmen bleiben mit ihrer ursprünglichen Einstellung reproduzierbar. Im externen Filmordner enthält `earn-sources-20261230-104741/` die vor Einführung der Straßenroute gesicherten Quellfassungen und die in den jeweiligen Buildmanifesten verzeichneten Regiedateien aus `film`, `film2` und `film-bots`. Die Prüfsumme von `SHA256SUMS` lautet `3882f62ae699e871c86c95248cd33976f9565644b7678ab4b474d3c5ef70328e`. Für die Reproduktion eines früheren Laufs sind dessen eigener Buildstand, Parameter, privater Filmspielstand und Assetprüfung maßgeblich.

Die zuerst kompilierten Straßenrouten in `film2` und `film-bots` liegen getrennt unter `earn-sources-road-20261230-105645/`. Prüfsumme der dortigen `SHA256SUMS` ist `b41054949da48e9b8c2b6497f018744fa866008fbcea005a4e37496c9a00ede9`. Das dortige `road.rs` hat die Prüfsumme `abcb95e98bdf8364cf0d9d75c586295a382486fb3d18b7f796adcf5d20c3ff6a`. Die Folgefassung begrenzt die berechneten Eingabeachsen auf den erlaubten Bereich von −1 bis +1, damit Gleitkommarundung bei vollem Ausschlag keine ungültige Eingabe auslöst.

## Zwei getrennte Zeitquellen

- Im erweiterten Solo liefert das Spiel den bestätigten Weltrahmen und die Zeit aus `phase_tick` und `carry_bits`. Die erste Protokollzeile zur Uhr heißt `EARN TIME timing=confirmed_world`.
- Nur für `--mode earn --compact` ohne erweiterten Besitzer wird das ausdrücklich ausgewählte `compact_tool_only_profile` akzeptiert. Diese reguläre Werkzeugkarriere liefert keine erweiterte Weltuhr. `EARN TIME timing=bevy_app` kennzeichnet dann `frame` als App-Rahmen und `sim` als verstrichene Bevy-Zeit einschließlich Ladephase. Für Intervalle die Werte desselben Laufs subtrahieren. `source` bleibt die tatsächliche Sequenz des Spiels.
- `clock` bezeichnet in beiden Fällen die Bildnummer der Aufnahmeregie. Der Zustand wird vor dem nächsten Spielschritt gelesen. Im Rohmaterial die tatsächlich gezeichnete Bestätigung im Umfeld dieser Bildnummer prüfen.

## Nachweiskette

[walk.rs](earn/walk.rs) nutzt den bestätigten Standort und den aktuellen Schnee für die Laufrichtung. Beim ersten Werkzeug duckt sich der Spieler, schaut nach unten und geht mit gehaltenem Wärmeeinsatz voran. Das Feldbuch öffnet erst, wenn der Kontostand den Preis des nächsten noch nicht gekauften Werkzeugs erreicht.

`EARN OPEN`, `REVIEW` und `ORDER` protokollieren die Absicht. Erst `EARN PURCHASE` weist die passende Ausgabendifferenz, Besitz und Auswahl gemeinsam nach. Es enthält Werkzeug-ID, Preis, Salden, Fläche und Zeiten. `EARN STATE` und `EARN STORAGE` zeigen Zwischenstände und die tatsächlich belegten kompakten Frostkacheln. Bei `EARN BLOCK` oder einer nicht aufgelösten Bestellung keine Freigabe erteilen.

### Ruhiger Vorher-nachher-Schwenk

[sweep.rs](earn/sweep.rs) richtet den Blick in der aktuellen Spielerperspektive aus. `--setting EARN_SHOT sweep` verwendet ohne weiteres Kaufziel das beim Laden tatsächlich ausgerüstete Handwerkzeug. Um einen bestätigten Kauf unmittelbar vor der Einstellung zu zeigen, zusätzlich `--setting BUY_LIMIT` mit der gewünschten Stufe setzen. Im Solo mit laufenden Roboteraufträgen ist der Vergleich gesperrt.

```powershell
python docs/marketing/02-capture/launch.py bogen01 --root $film --exe check --mode earn --compact --slot-copy atem01 --setting EARN_SHOT sweep --fps 30 --resolution 1080 1920 --frames 55 860 1 --max 925
```

Dieses Beispiel setzt den zuvor gespeicherten privaten Take `atem01` voraus. Bei einem anderen Aufnahmeprofil die dazu passende Aufrufvariante ohne `--compact` verwenden. Der Schwenk läuft ab der bestätigten Anfangshaltung standardmäßig rund 22,15 s. Bei späterer Ladebereitschaft das Aufnahmefenster entsprechend verlängern.

| Einstellung | Standard und Bedeutung |
| --- | --- |
| `SWEEP_BEARING` | 0° relativ zur Startblickrichtung, zulässig sind −180° bis 180° |
| `SWEEP_ARC` | 76° bei Atem und Feuerstock, sonst 88° Gesamtwinkel, einstellbar von 10° bis 150° |
| `SWEEP_RANGE` | Aus der Werkzeugreichweite geschätzter horizontaler Zielabstand, einstellbar von 0,15 bis 25 m. Größere Blickweite erhöht niemals die Spielreichweite. |
| `SWEEP_PASS_S` | 5,2 Sekunden je Durchgang, zulässig sind 2 bis 18 Sekunden |

Der Spieler bleibt stehen. Nach 2,8 s Ruhe fährt der Blick zum linken Rand, bleibt dort 0,65 s stehen, bearbeitet den ferneren Bogen, wechselt auf die Nachbarspur und fährt zurück. Alle Schwenks bremsen bis zum Stillstand ab. Nach weiteren 0,65 s am Rand geht der Blick wieder in die ursprüngliche Haltung. Die Schlussansicht bleibt 3,2 s stehen.

Für das Vergleichspaar je ein Bild aus der Mitte der Ruheintervalle `EARN PLATE_BEFORE` bis `LEAD_END` und `EARN PLATE_AFTER` bis `TAIL_END` auswählen. `EARN HAND_SWEEP` beschreibt nur den gedrückten Wärmeeinsatz. Ein verwertbarer Lauf braucht `matched=true`, positives `added_m2` und einen sichtbaren Unterschied am tatsächlichen Motiv. Die Regie vergleicht dazu den gelesenen Kamerastandort mit einer Toleranz unter 1 mm und die Differenz der beiden normierten Blickvektoren unter 0,0005. Diese Messung gilt für die native Spieleransicht. Eine zusätzlich verwendete externe Kamera separat vergleichen. Den identischen Bildausschnitt, zwischenzeitliche Verdeckungen, neues Gras und eventuell sichtbare Effekte im Rohbild prüfen.

### Roboter

`--mode robots` braucht eine eigene Kopie eines regulär erspielten, erweiterten Solo-Spielstands mit aktiver Originalstation, Industrie, Laufwerken, Stromprofil und ausgerüsteter Lava-Gun. Der kompakte reine Werkzeugspielstand eignet sich dafür nicht. Das ausgewählte Generatorprofil erlaubt die Versorgung über Solarstrom. Die Regie kauft keinen Generator.

1. [yard.rs](earn/yard.rs) sucht im tatsächlich generierten Stationsumfeld trockenen, zugänglichen Boden nahe dem Dorf. [robots.rs](earn/robots.rs) lässt den Spieler hingehen und mit der Lava-Gun die Fundamentflächen und den Kabelweg freilegen.
2. [jobs.rs](earn/jobs.rs) blättert auf die angebotenen Feldbuchseiten. Die Regie lässt für Speicher, Solarpanel, kleinen und großen Roboter jeweils ein eigenes Angebot prüfen und bestätigt nur eine neue Angebotsnummer. `EARN INDUSTRY_PAID` verlangt genau einen passenden neuen bezahlten Eintrag und die übereinstimmende Belastung.
3. Sobald die Anlage genügend Strom gespeichert hat, richtet der Spieler den Blick auf echte verschneite Arbeitsflächen. Er gibt dem großen Roboter eine Route, pausiert ihn, weist dem kleinen seine Route zu und setzt den großen fort. `EARN COMMAND` verlangt den neuen Auftrag mit realen Wegpunkten oder den passenden bestätigten Pausenzustand.
4. `EARN ROBOT` enthält Position, Auftragsnummer, Aktivität und die zuletzt bestätigte Fläche. `power` gibt, soweit vorhanden, Roboter-ID, kumulierte installierte kWh und Anzahl der Lieferungen wieder. `EARN BOTH_WORKING` erfordert für beide Größen im selben Schritt den Zustand `Working` und jeweils positive Fläche. `EARN VILLAGE_WORK` verlangt zusätzlich die Position des Spielers innerhalb eines tatsächlichen Dorfradius. Der räumliche Nachweis allein belegt keine erkennbare Dorfansicht. Die Bilder separat auf sichtbare Arbeit, Bewegung und Dorf prüfen.

Die Standortsuche, Versorgung und Route sind abhängig vom Seed und dem geladenen Umfeld. Kann das Spiel die Originalstation, ein Angebot, beide Aufträge oder die Versorgung nicht bestätigen, bleibt der entsprechende Beleg offen. Aus einer simulierten Absicht oder einer pausierten Maschine folgt keine Werbeaussage.

### Fahrzeuge

[drive.rs](earn/drive.rs) setzt für `--mode fleet` die passende erweiterte Garage und ein fokussiertes Spielfenster voraus. Bei ausgeblendetem, unfokussiertem Fenster bleiben die Eingaben gesperrt. Die Regie nutzt die Zifferntasten zur Auswahl und Eingabe zur Bestätigung. Sie gleicht Kauf und Auswahl mit dem Garagenbuch und dem Spielkonto ab. Die drei ersten Waldplanet-Fahrzeugstufen kosten am gepinnten Stand zusammen 35.600. Bei getrennter Aufnahme deshalb vorab mindestens diesen Restbetrag im gleichen erweiterten Profil erspielen. Die tatsächliche Preisentscheidung erfolgt in der Garage.

`EARN VEHICLE` mit positivem Betrag belegt den Kauf, ein Betrag von null das Einsteigen in ein vorhandenes Fahrzeug. `EARN DRIVE` kennzeichnet die Fahrabsicht. Erst die Bilder und der Vergleich der bestätigten Zustände zeigen den Fahrweg und eine mögliche Auftauwirkung. Ein Fahrzeug ohne Wärmewerkzeug liefert keinen Beleg für maschinelles Auftauen.
