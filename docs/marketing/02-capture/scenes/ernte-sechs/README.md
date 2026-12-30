# Auf dem bereits gegangenen Weg zum Doppelbrenner

Die [Eingabe](controls.tsv) beginnt am Dorfeinstieg in einer eigenen Kopie der bezahlten Stufe 6. Sie legt in 1.326 aktiven Bildern rund 1.572,204 m im regulären Sprint zurück. Nach fünf weiteren Bildern übernimmt die normale [Straßensteuerung](../../director/industry/earn/road.rs) von der tatsächlich erreichten Position. Bis dorthin bleibt die Wärme ausgeschaltet.

## Quellen der Anfahrt

[weg.tsv](weg.tsv) enthält die ersten 16 vollständigen Straßen aus der [vorherigen Anfahrt](../ernte-fuenf/) und die nächsten 15 Abschnitte aus dem regulären Lauf `eisern13`. Die erste teilweise befahrene Straße 71146133274862 wurde bei der Wiederaufnahme weitergegangen. Die letzte unvollständige Straße 67512590941599 ist ausgelassen. Vor ihr ist der Spieler bis zur Abzweigung gekommen. Deshalb endet der Sprint bei 26,50 m auf der 31,545 m langen Straße 67753109110231. Von dort liegt der nächste Knoten weiter vom Dorf entfernt, was der normalen Auswahl der Bewegungsrichtung entspricht.

Der [Anschlussprüfer](../ernte-karte/anschluss.py) rekonstruiert die Wegliste aus dem externen Laufbericht, dem Manifest und den dort bestätigten Eingaben. Er kontrolliert die frühere Strecke, den Guthabenzuwachs bei gleichbleibendem Werkzeug, die gespeicherte Kopie und die Lage der Wege auf Seed 42. Bei einer fehlenden Speicherbestätigung, einem Aufnahmeabbruch oder einer Ausweichbewegung endet die automatische Wegberechnung. Das Skript greift weder auf den Spielstand noch auf eine laufende Anwendung zu.

```powershell
$scenes = "docs/marketing/02-capture/scenes"
python -B "$scenes/ernte-karte/anschluss.py" $film eisern11 --check "$scenes/ernte-fuenf/weg.tsv"
python -B "$scenes/ernte-karte/anschluss.py" $film eisern13 --previous "$scenes/ernte-fuenf/weg.tsv" --check "$scenes/ernte-sechs/weg.tsv"
python -B "$scenes/ernte-karte/anlauf.py" "$scenes/ernte-sechs/weg.tsv"
```

Der [Starter](../../launch.py) benötigt den externen Stamm `$film` mit dem tatsächlich eingesetzten Industrieprofil auf `cb18269055c43aba87b0616dcf756e516700c02a`. Die bestätigte Kaufaufnahme mit geänderter Feldbuch-Prüfsumme steht im Beispiel in `$stufe6`. Der reguläre Kauf muss vor der folgenden Fahrt abgeschlossen sein.

```powershell
$start = "docs/marketing/02-capture/launch.py"
python $start sechskauf --root $film --exe hofbau --industry --slot-copy eisern13 --mode earn --fps 30 --resolution 1080 1920 --setting APPROACH 78 --setting BUY_LIMIT 6 --setting REVIEW_S 2.45 --frames 60 396 1 --max 610 --save-frame 396 --save-hold
```

Nach der Kontrolle von `EARN PURCHASE`, der tatsächlichen Speicherbestätigung im Spiel und der beiden Prüfsummen kann die neue Kopie als Quelle dienen.

```powershell
$stufe6 = "sechskauf"
python $start sechsfahrt --root $film --exe hofbau --industry --slot-copy $stufe6 --mode earn --fps 5 --resolution 960 540 --recipe "$scenes/ernte-sechs" --setting CROUCH 0 --setting APPROACH 1331 --setting EARN_ROUTE road --setting ROAD_HOME_M 25 --setting BUY_LIMIT 6 --setting EARN_TARGET 503 --setting REVIEW_S 0.6 --frames 60 4200 100 --max 4500 --save-hold --timeout 2500
```

## Verifikation der Aufnahme

Die echte Aufnahme `eisern14` zeigt den Kauf bei der Quellnummer 5827. Die normale Bestellung in Dateibild 248 und der Besitznachweis bei 322 bestätigen 225 Ausgaben für Stufe 6. Die Fläche blieb bei 341,828891 m². Das Guthaben ging von 228,128891 auf 3,128891 zurück. Die erste Speichermessung nach der Wiederaufnahme bestätigt 18.536 gemischte Kacheln und 4.745.216 gemischte Bytes. Über die gesamte vorherige Arbeitsphase ergaben sich 40,60 zusätzliche Mischkacheln pro neuem Quadratmeter.

**Diese erste Kaufaufnahme scheidet als Weiterlauf aus.** Das Spiel meldete bei 399 eine verweigerte Ersetzung des alten Feldbuchs. Quell- und Zielprüfsumme blieben beide bei `68caaf2326816cef64336038aaf191610932cdb57386c7aacbb7390f1e5c5cc2`. Das Protokoll `logs/eisern14.log` hat die Prüfsumme `9956d7213e6d95f622934e7ebd36525aa65be8f7d277386811d0322cf6ee1fb0`. Das tatsächliche Ende des Prozesses mit Rückgabewert null allein bestätigt keine erfolgreiche Speicherung.
