# Eisplanet · Hörvergleich 4

[Vergleich öffnen](index.html) · [Messwerte](messwerte.csv) · [Spielprotokoll](spiel.json) · [Aufnahmen, Urheber und Lizenzen](../../../assets/audio/CREDITS.md) · [E225](../../../tickets/E225.md)

**A** spielt den Stand `7adb44e1`, **B** die neue Fassung. **V** spielt beide nacheinander. „Pegel angleichen“ senkt jeweils die lautere Fassung auf den RMS-Pegel der leiseren. Ohne Angleichung bleibt der tatsächliche Pegelunterschied erhalten. **M** markiert die Nummer für die Nacharbeit. Die Notizen und Markierungen bleiben im lokalen Browserprofil. Unter „Nacharbeit“ lassen sie sich kopieren, als JSON sichern und an einem anderen Speicherort wieder einlesen. Bei blockiertem Browserspeicher vor dem Schließen exportieren.

| Nr. | Hörprobe |
| --- | --- |
| 01–47 | Bisherige Reihenfolge für Werkzeuge, Treffer, Bewegung, Jetpack, Versorgung, Menü und Belohnungen |
| 48 | Reibrad allein. Bei 03 können Flamme und gemeinsame Zündung abgehört werden. |
| 49–52 | Vier längere Umgebungen |
| 53–96 | Eis, Schnee und Wald |
| 97–132 / 133–168 | G-Klasse / Unimog mit Last, Schub, Drehzahlstufen und Gangwechseln |
| 169–178 / 179–190 / 191–204 | Cessna / Hovercraft / Raumschiff |
| 205–210 | Sechs simulierte Stereo-Fahrproben für den Prüfstand |

## Klanggestaltung

In der alten Fassung waren einige Ansätze zu gleichmäßig. Besonders Atem, Stein und Stahl sowie das Reibrad sollten durch ihren ersten Kontakt erkennbar werden. Dafür wurden kurze echte Transienten mit eigenen Luft-, Reibungs- und Verbrennungsgeräuschen verbunden. Das Reibrad kratzt einmal, die Flamme bleibt bewusst leise. Der Schritt verdichtet hörbar Schnee. Plasma bekommt einen hellen, rasch kippenden Ton über einem kurzen Impuls. Auf den Druckstoß des Jetpacks folgt ein kurzes Ausbrennen. Bei Menü und Rückmeldungen bilden kleine mechanische Anschläge, Rastpunkte und Resonanzen eine gemeinsame Klangfamilie.

61 verschiedene CC0-Aufnahmen liefern Arbeitsmaterial. Die Generatoren schneiden, filtern und schichten es mit eigenen Signalen. FFT und inverse FFT formen unter anderem die spektralen Hüllkurven und Resonanzen. Beim [Motorprüfstand](../../../tools/firing_order/README.md) bleiben die Zündfolge, die Lastpunkte und die zwei Perspektiven von Firing Order erhalten. Reale Anlasser, Auspuffimpulse, Ansauggeräusche und Schaltkontakte prägen den Charakter. Die Ausschnitte liegen beim jeweiligen Generator. Zur Laufzeit werden die fertigen WAV-Dateien geladen.

## Prüfung und Grenzen

**Einzelklänge.** Alle 210 WAV-Dateien sind gegenüber A im PCM-Inhalt verschieden, bei identischen Längen, Kanalzahlen und 48 kHz. Der höchste neue Spitzenwert liegt bei −1,00 dBFS. Der größte absolute Unterschied im mittleren Pegel beträgt 2,43 dB. Erneute Erzeugung aus den Quellen in einem leeren Ausgabebestand ergab 210 bytegleiche WAV-Dateien. Die Validatoren für die 108 Motordateien, 44 Materialklänge und vier Umgebungen liefen erfolgreich. Die sechs Stereo-Fahrproben dienen nur der Vorschau.

**Hörprobe.** Einzeldateien und Ausschnitte aus dem Spiel wurden in A/B verglichen. Besonders deutlich sind der kurze Anlauf der Brenner, die Trennung von Reibrad und Gas sowie die Unterschiede zwischen Ansauggeräusch und tieferem Diesel. Der Modus „Im Spiel“ zeigt den gesamten Mix zum gewählten Ereignis. Mehrere Einträge können auf dieselbe Szene verweisen. Die Abhörprobe einer Szene belegt weder jeden einzelnen Drehzahlpunkt noch jeden Perspektivwechsel.

**Spiel.** 24 Paare aus 48 isolierten Aufnahmen desselben lokalen Windows-Builds mit gleicher Balancing-Datei. Geprüft wurden 14 Werkzeugaktionen, fünf Fahrzeuge beim Beschleunigen, ein lokal simulierter Jetpack-Partner, Kauf und Ablehnung sowie drei Solo-Materialproben aus der älteren E110-Testwelt. In den Audiopfaden der ausgewählten Läufe gab es keine protokollierten Ladefehler. E110 meldete insgesamt Fehler. In beiden Fassungen fehlen Versorgungsmodell-LODs, bei Gletscher und Kristall meldet E125 außerdem einen Archivfehler. Die Audiokanäle für Kontakt und Bruch waren aktiv. Die Gesamtprüfung von E110 und der gemeinsame Blindvergleich im echten Zwei-PC-Koop mit Warnungen, Innen-/Außenwechsel und Wiedereinstieg bleiben offen. Playtest-Feedback zum gemeinsamen Mix ausstehend.

**Wiedergabe.** Beide Ausgaben der Seite verwenden dieselben verlustfrei kodierten FLAC-Daten. 420 Einzeldateien und beide Summen von Zündung und Flamme wurden gegen die PCM-Samples geprüft, die 48 Stereo-Ausschnitte dekodiert. Die Browserprüfung umfasste außerdem A/B-Wechsel, Pause, Markierungen, Notizen und Export. Die Seite läuft lokal mit ihrem Unterordner `media` oder als einzelne HTML-Datei.

## Hörfreigabe und Integration am 28.12.2026

Der Auftraggeber hat alle Nachher-Fassungen freigegeben. Die 210 dekodierten B-Spuren der Einzel-HTML stimmen samplegenau mit den WAVs aus `8f0ffbae` überein. Der Paketplan `Get-AssetPlan` aus [Package-Library.ps1](../../../tools/studio/build/Package-Library.ps1) enthält alle 204 Spielgeräusche. Die sechs simulierten Fahrproben 205–210 sind ausschließlich für den Vergleich bestimmt.

Die separate Waldplanet-Vorschau enthält auf diesem Stand 21 unveränderte WAVs aus der freigegebenen Auswahl. Der ältere Test `forest_preview_audio_probe.py` erwartet für Schnee noch `step_schnee.wav`. Im Spiel verweist der Schritt auf Nr. 19 (`step_ice.wav`). Dateipfad, Materialauswahl und Wiedergabe wurden im Einstieg und im Schrittmodul geprüft. Auf dem separat geprüften E263-Stand `96ddb966` besteht der aktualisierte Test mit 22 passenden Dateien einschließlich der einzelnen Feuerzeugzündung. Dieser Stand gehört zur parallelen Werkzeugentwicklung.

## Reproduktion

Vom Repository-Stamm aus zuerst nach der [Anleitung zur Klangerzeugung](../../../assets/audio/CREDITS.md) rendern. Die Galerie verwendet Git mit Zugriff auf die historische Revision, Python, NumPy und SoundFile. Getestet unter Windows mit NumPy 2.5.5 und SoundFile 0.14.0. Der Prüfstand benötigt MinGW g++. Die vorhandenen Spielausschnitte sind über die Prüfsumme an die neue Spielbank gebunden.

```powershell
python -B assets/audio/ice_layers/audit_ice_layers.py
python -B tools/firing_order/validate.py
python -B -c "from tools.studio.ambience.verify import verify_assets; verify_assets()"
python -B tools/audio/foley_gallery.py --standalone "$env:TEMP/Klangvergleich-Runde4.html"
python -B tools/audio/verify_foley4.py docs/audio/foley4/messwerte.csv
```

Für neue Spielaufnahmen zwei Verzeichnisse `r4-origin` und `r4-final` mit identischer `eisplanet.exe` und jeweils passendem `assets` anlegen. Der verwendete Build hat SHA-256 `4a80b7db01849d77932ac0434b323c9d15de98d0890bf6437696d9c1a09fef8f`. Ein separates Testprofil je Lauf benutzen. Der Import erwartet folgende Anordnung unter einem gemeinsamen Arbeitsordner.

- Die Fälle aus [spiel.json](spiel.json) über `--solo` starten. Bei `EISPLANET_REVIEW_CASE` den ersten Bindestrich durch einen Doppelpunkt ersetzen, etwa `tool:atem`. Größe `EISPLANET_REVIEW_SIZE=1280x720`, Werkzeugphase `EISPLANET_REVIEW_TOOL_PHASE=all`, eigener PNG-Pfad pro Lauf. Für Werkzeug, Fahrzeug, Jetpack und Maschinen wurden 215, 360, 470 und 920 Frames angesetzt.
- Mit [capture_game_process.ps1](../../../tools/audio/capture_game_process.ps1) nur die jeweilige Prozess-ID samt exaktem EXE-Pfad aufnehmen. Unter `r4-test-<origin|final>-<Fall>-<Lauf>/` liegen `game.err` und `game.wav` in Stereo mit 44,1 kHz. Der Import nimmt je Fall das zuletzt geänderte Verzeichnis.
- Für Schnee, Gletscher und Kristall [review_e110.ps1](../../../tools/audio/review_e110.ps1) im Modus `Solo` verwenden. Ablage unter `r4-ice-<origin|final>/solo-<snow|glacier|crystal>/` mit `game-live.wav` und `game.stderr.log`. Ein separater Wiederholungslauf unter `r4-crystal-final/solo-crystal` hat Vorrang.
- Die Schreibzeit der Originalaufnahme erhalten. Der Zuschnitt richtet sich näherungsweise nach der UTC-Zeit im Log und dem Aufnahmeende. Die Samples selbst bleiben unverändert. `python -B tools/audio/foley_scenes.py <Arbeitsordner>` erzeugt `spiel.json` und `media/spiel.js`. Danach die Galerie erneut bauen und prüfen. Die Rohprotokolle verbleiben lokal.
