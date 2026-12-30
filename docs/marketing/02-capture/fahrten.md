# Vom Waldweg zum Dorf

**Interner Nachdreh auf dem bezahlten Kompaktstand `cb182690`.** Das gekoppelte HD-Profil bleibt gesperrt. Neben einer abgeschlossenen Aufnahme nennt der [Rollenkatalog](rollen.csv) auch Material, das nur der Messung dient. Dass ein Take eine gültige Bildfolge hat, ist keine gestalterische Freigabe.

## Der erste Wagen

Der Kauf in `kurve05` erfolgt aus einer gesonderten Kopie von `eisern18`. Im Feldbuch stehen vor dem Kauf 3.603,87653783 Einheiten zur Verfügung. Beim Auftrag in Bild 109 ist der Wagen nicht im Besitz. Bild 111 bestätigt Auswahl und Besitz sowie 3.600 Einheiten Ausgabe. Die erste Pose in Bild 214 belegt den Sitzplatz, 6,0 kWh und den Rest von 3,87653783. Der erste Druck auf W liegt in Bild 238. Fahrt und Höhe kommen aus dem Spiel. Die Weltfläche steigt durch die Fahrt allein nicht.

Der [Fahrplan](director/industry/earn/drive/tour.rs) steuert erst nach der bestätigten Bestellung und dem regulären Einstieg. `FILM_DRIVE_KEYS=1` schaltet im separat gebauten Kameraprogramm die Zeilen `# DRIVE` in `controls.tsv` ein. Jede Zeile enthält nach den beiden Worten eine Zeit in Millisekunden ab dem Sitzwechsel und die vollständige Tastenbelegung. `-` lässt los. Die Ereignisse erreichen nur das eigene unsichtbare Bevy-Fenster. Das Feldbuch, eine Änderung der Sitzposition oder Fokusverlust beenden den Lauf mit `TOUR_STOP`. [archiv.py](archiv.py) weist einen solchen Take ab.

Reproduktion ab dem externen Arbeitsordner mit einer neuen Filmkennung, dem [Launcher](launch.py), der bestätigten Vorgängerkopie im privaten Slot und dem Messprotokoll in `02-capture/raw/kurve05/ereignisse.txt`. Der Quellstand der mit `--industry` gebauten Regie liegt in `02-capture/build/drehfahrt/`. Die Bildfolge und ihre Eingabetabelle liegen in `02-capture/raw/kurve05/`.

```powershell
$D = 'e311/docs/marketing/02-capture'
$R = 'Eisplanet-Intern/02-capture/raw'
python -B "$D/launch.py" nachfahrt01 --industry --exe drehfahrt --slot-copy eisern18 --mode fleet --fps 30 --setting FLEET_LIMIT 1 --setting DRIVE_KEYS 1 --recipe "$R/kurve05" --resolution 1080 1920 --frames 205 512 1 --max 542 --mood clear-ice-day
```

Bei der Kontrolle der Fahrt nahe der Hütte wirkte das Rad an der Treppe wie ein Schnitt durch das Holz. Die Messung an der frontalen Kontrollfahrt `kurve04` zeigt noch rund 1,7 m Abstand. Der optische Konflikt bleibt. Für den kurzen Hochformatschnitt endet die Fahrt in `kurve05` daher bereits in Bild 305. Die frontalen Ansichten mit leerem Sitz bleiben draußen. Diese Profilvariante zeigt im Wagen keine Fahrerfigur.

## Zweiter Blick auf dieselbe Hütte

Der Sprung aus dem Schnee auf den freigelegten Heimweg vergleicht `morgen06` aus `eisern16` mit `morgen05` aus `wohn04`. Es liegen elf gesicherte Arbeitsabschnitte dazwischen. Die Bilanz steigt um 624,08589974 m², davon liegt nur ein Teil im Bild. Die [gemeinsame Kamerafahrt](scenes/morgensteg/rail.tsv) folgt in beiden Sitzungen denselben Koordinaten. Die [Abendfahrt](scenes/dorfabend/rail.tsv) beginnt am Schild, führt zum Küchenfenster und endet über den Dächern.

Die zwei kleinen Roboter in `duft12` wurden getrennt bezahlt. Die [Übersicht](scenes/kleeduo/rail.tsv) hält beide Wege im Bild. Der zweite Auftrag und das gemeinsame Arbeiten sind als Ereignisse erhalten. Zeitweise wartet ein Roboter auf Versorgung. Die Sichtprüfung trägt weder einen Dauerbetriebs- noch einen Energieautarkie-Claim.
