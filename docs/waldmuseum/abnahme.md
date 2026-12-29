# Waldmuseum – Prüfung vom 29. Dezember 2026

**Geprüfter Code und Assets** [b8cec5e42172cf3b0c0bedeb512ef5702b9dfd6e](https://github.com/jan-niklas-sommer/lunar-cleaner/commit/b8cec5e42172cf3b0c0bedeb512ef5702b9dfd6e)

**Rahmen** Windows x86_64-pc-windows-gnu, rustc 1.99.1, Bevy 0.20.1 und das im Projekt gepinnte Lunex. Eigenes Cargo-Ziel im neuen Worktree, optimiertes Dev-Profil. Der Bildschirmnachweis stammt aus dem separaten Bevy-Beispiel am festen E247-Waldkörper. Die Laufzeit lädt das bestehende Balancing. Seed 42, Radius 2 000 m, nominale Schneehöhe 0,15 m und der Startweg entsprechen der E247-Vorführung. Verwendet wurde das Standardprofil ohne optionalen HD-Hof, Katalog `7f0e45b7422c3265`.

[Film](waldmuseum.mp4) · [Einzelbild der Freilegung](freilegung.jpg) · [Fertiges Fundbuch](fundbuch.jpg) · [Vitrine](vitrine.jpg) · [Filmverlauf](film.tsv) · [Alle 16 Orte](feldrunde.tsv)

## Technische Prüfung

| Prüfung | Beobachtung |
| --- | --- |
| Cargo | Beispiel mit `--offline --locked` gebaut und gestartet. 11 von 11 gefilterten Museumstests bestanden in 64,49 s. Die 227 übrigen Tests aus eingebundenen Modulen waren abgewählt. Warnungen stammen aus eingebundenen Bestandsmodulen, überwiegend ungenutzten Re-Exports und einer veralteten Atomic-Methode. |
| Weltgenerierung | Seeds 42, 17 und 91 mit je 16 Funden in 13, 13 und 11 Dorfgebieten. Jeweils dieselben IDs, Posen und Katalogschlüssel bei umgekehrter TOML-Reihenfolge. 136 817, 123 181 und 119 929 belegte Zellpositionen über die jeweiligen Masken. Auflage, trockenes Terrain, Abstände und Versorgungsstandorte geprüft. |
| Grenze | Die Berührung der Mitte oder des Randes außerhalb der Kontur reicht nicht. Ein Frostwert unmittelbar vor und einer ab der konfigurierten Grenze wurden für alle sieben Familien geprüft. Doppelzustellung, überlappende Beiträge und erneutes Lesen ergeben keine zweite Bergung. |
| E249 | Das erste Fossil liegt vom regulären Startpunkt 39,355 m entfernt. Über den vorhandenen Bewegungscontroller auf 0,355 m herangelaufen, mit einem vorhandenen Werkzeug freigelegt und nach Quellenfolge 2 wiederhergestellt. Solo-Checkpoint 10 575 Byte, Host-Checkpoint 10 602 Byte. Beide enthalten nach dem Kaltstart genau einen Fund und dieselbe Fläche. Gültige Grundoberfläche, kein integrierter Gebäudekollisionstest. |
| Lokaler Koop | Echte lokale Host- und Gastverbindung über Loopback. Bestätigter Gastimpuls, Ablehnung, wiederholte Zustellung, Abbruch, Wiederanmeldung und Aufholen über die bestehende Replikation geprüft. Zweiter Test über die Sitzung mit Host-Bergung und identischem Gastbuch. Kein Gastwallet und keine zusätzlichen Gastansprüche. |
| Speichern | Teilweise Freilegung und vollständige Sammlung über den vorhandenen globalen Adapter auf die Platte geschrieben und zurückgelesen. Im Eingabetest 204 912 Byte für die ganze Weltdatei mit 16 abgeleiteten Einträgen. Die getrennte Prüfung des kompakten Frostzustands rekonstruiert alle 16 aus 901 570 Byte. Keine neue Save-Struktur. |
| Eingabe | Erreichbare Zielstrahlen und Zielhilfe für sämtliche 16 Orte. Zusätzlich je ein Objekt aller sieben Arten ausschließlich über simulierte 720p-Mauspixel auf dem jeweils aktualisierten Dreiecksnetz geborgen. In Tafelreihenfolge 8, 6, 12, 17, 8, 5 und 4 wirksame Eingabeschritte. Keine Behauptung über einen menschlichen Mausdurchlauf. |
| Buch | 16 verschiedene Titel und Tafeln, 7 Schatten, Wechsel zwischen Exemplaren, gesperrte Vitrine vor dem Fund, Fokusfreigabe bei Abbruch und Auswahlwechsel nach Ersetzung eines gleich großen Bestands geprüft. Trefferflächen des Buchs bei 1280 × 720, 2560 × 1080 und 1024 × 576 logischen Pixeln geprüft. |
| Bewegung und Assets | Hüllzylinder jedes Modells an vier Blickrichtungen und 32 Zeitpunkten im Bild. Die sieben Hüllen wurden aus den unveränderten Dreiecken und den passenden Masken reproduziert. 23 Fundgrafiken und 8 Buchgrafiken bytegenau aus ihren SVG-Quellen exportiert. 19 eigene Rust-Dateien bestehen `rustfmt --check`. |

## Bildnachweis

Die [14 Sekunden lange Aufnahme](waldmuseum.mp4) hat 350 vollständig dekodierte Bilder mit 1280 × 720 Pixeln und 25 Bildern pro Sekunde. Die Beispielsteuerung benutzt die eingebaute Zielhilfe, wartet an zwei Freilegungsständen und öffnet das Buch für den Rundgang. Das aktive Spiel öffnet es ausschließlich auf Benutzereingabe. Es gibt keine nachträglich eingesetzten Zeichnungen oder geänderten Spielstände im Film.

| Bilder ab 0 | Was zu sehen ist |
| --- | --- |
| 0–21 | Geschlossene Wehe, noch kein Eintrag |
| 22–61 | Unbekannter Umriss und Suchhinweis |
| 62–125 | Zurück an der Fundstelle. In Bild 125 sind 94,977 % frei und das Buch ist noch leer. |
| 126–147 | Der nächste bestätigte Puls erreicht 99,992 %. Ein Fund wird angehoben. |
| 148–167 | Das ursprüngliche Bett bleibt am Ort. |
| 168–236 | Titel, Zeichnung, Geschichte und Ortsangabe der Zeitschnecke |
| 237–305 | Drehbares Fundstück ohne den ortsfesten Untergrund |
| 306–349 | Rückkehr zur Zeichnung. Die bezahlte Fläche bleibt seit Bild 126 bei 1,374998 m². |

Die [Ultrawide-Runde](feldrunde.tsv) enthält sieben Beobachtungen je Fundort bei 1720 × 720. Alle 112 Bilddateien wurden lokal dekodiert und auf Größe, Bildinhalt, Reihenfolge, Zuordnung und getrennte Zeichnungs- und Modellansicht geprüft. Der Rundgang endete mit 16 von 16 Einträgen, sieben Tafeln und 52,726449 m² bestätigter Gesamtfläche. Die kleinste Freilegung bei den aufgenommenen Bergungen betrug 98,251 %. Die relative Fläche der Exponatmaske ist vom vergüteten Boden in Quadratmetern zu unterscheiden.

Die Protokolle enthalten die Namen der lokalen Rohbilder zur Reproduktion. Im Git-Branch sind die kompakten Vergleichsbilder, der Film und beide Protokolle enthalten. Die unkomprimierten Bildfolgen und die ausführbare lokale Spielkopie bleiben außerhalb von Git.

## Sichturteil

Ziel war ein Fund, dessen Form erst beim Schmelzen zu lesen ist. Vergleichspunkt war die erste isolierte Probe mit der älteren E200-Ausführung. Bei der Spirale traten anfangs die schlichte Geometrie und die harte Grenze am Sockel stärker hervor als das Exponat. Die gepaarten Cozy-Modelle zeigen feinere Rillen und Seitenstücke. Die weichere Schneeauflage gibt die ursprüngliche Form schrittweise frei. Die endgültige Kamera lässt auch dem Mast der Wetterwarte und dem hohen Sternenei beim Anheben Platz.

In der Vitrine waren die hellen Knochen auf hellem Papier zu schwach abgesetzt. Die türkise Fläche hebt die Rippen ab. Der feste Untergrund wurde aus der Ansicht entfernt. Die langen deutschen Fundtexte, die ergänzten Bilddetails und der Fortschritt auf beiden Seiten wurden an den echten Spielbildern gesichtet. Die Prüfszenen belegen die Nahansicht. Eine Aussage über die Lesbarkeit aus jeder Entfernung im Hauptspiel wäre verfrüht.

**Playtest-Feedback ausstehend.** Das Beispiel und der Film sind stumm. Es gibt kein Hörurteil und keine Freigabe der integrierten Spiel- oder Koop-Runde.

## Zweite Prüfung und lokale Kopie

- Die elf Tests liefen zusätzlich gegen eine isoliert ausgepackte Quellkopie von `origin/main` bei `82099ae5e19ff5b9072076cce0ecc8410bd00679`. Die Museumspfade wurden dort zum Test ergänzt und mit `rustc --test` gegen die bereits von Cargo gebauten Abhängigkeiten geprüft. Elf bestanden in 96,35 s. Die weitere Quellkopie `161a49d893cf2add0b647bd80d8f9f19889565d4` bestand die Typprüfung einschließlich Tests (`rustc --test --emit=metadata`). Es gab keinen Merge und keine Aussage über den gesamten Spieleinstieg.
- Die lokale Windows-Kopie enthält die umbenannte, unveränderte Beispiel-EXE und die beiden Assetwurzeln. Mit dem vorhandenen [Paketwerkzeug](../../tools/studio/build/Package-Library.ps1) wurden 34 direkte DLL-Importe geprüft und die Lizenzbeilagen für 416 aufgelöste Pakete zusammengestellt. 219 Spieldateien wurden mit den Quellen verglichen. Das geprüfte Archiv enthält 1 429 Dateien, keine Spielstände. Der lokale Test ist keine Freigabe zur öffentlichen Verbreitung.
- Aus dem neu entpackten Archiv lief `Waldmuseum.exe --fresh --reduced-motion --site 9 --proof <neuer absoluter Ordner>`. Sechs Bilder mit 1280 × 720, 98,802 % freigelegt, genau ein Exponat und 0,864922 m². Die Szene überspringt das Anheben, zeigt [Blaue Fäden](blaue-faeden.jpg) sowie die 3D-Ansicht und legt keinen Save-Ordner an.
- Der optionale Aufruf `--normal-homebase` bricht auf der Basis `054a04f8` bei `NormalHomebasePlan::place` mit `no fully verified normal Homebase + dry coherent side-wing yard on frozen seed` ab. Der Plan wird vor dem Erzeugen des Museumskatalogs geprüft. Der abgelehnte Hof wurde weder ersetzt noch als bestandene E268-Szene gewertet.

## Reproduzieren

Von der Projektwurzel aus. Die Aufnahmemodi verlangen jeweils ein noch nicht existierendes absolutes Zielverzeichnis. Für die Tests mit Dateiveröffentlichung braucht Windows ein Dateisystem mit den Schreib- und Verknüpfungsrechten des vorhandenen Save-Adapters. Die Spielprobe benötigt für die 3D-Aufnahmen einen Grafikadapter. Der reine Testlauf startet kein Fenster.

```powershell
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_INCREMENTAL = '0'
$env:CARGO_BUILD_JOBS = '3'
cargo build --offline --locked --example forest_planet_museum
cargo test --locked --offline --example forest_planet_museum -- museum --include-ignored --test-threads=2 --nocapture
python -B tools/waldmuseum/caps.py --check
node art/waldmuseum/illustrations/export.cjs --check
node art/waldmuseum/paper/export.cjs --check
```

Die vorhandenen Protokolle lassen sich allein mit Python ab Version 3.11 prüfen. Für die Prüfung der Originalmodelle und der Rohbilder ist zusätzlich Pillow nötig. Die Grafikexporte verwenden Node.js mit `sharp`. Angaben zu den Quellen stehen in der [Werkstatt](../../art/waldmuseum/README.md).

```powershell
python -B tools/waldmuseum/check_run.py docs/waldmuseum/film.tsv
python -B tools/waldmuseum/check_run.py --all docs/waldmuseum/feldrunde.tsv

$env:WGPU_BACKEND = 'dx12'
$film = Join-Path $PWD 'target/museum-film'
$runde = Join-Path $PWD 'target/museum-runde'
./target/debug/examples/forest_planet_museum.exe --clip $film --site 1
./target/debug/examples/forest_planet_museum.exe --proof $runde --tour --wide
python -B tools/waldmuseum/check_run.py $film
python -B tools/waldmuseum/check_run.py --all $runde
ffmpeg -framerate 25 -i "$film/frame-%04d.png" -c:v libx264 -preset slow -crf 17 -movflags +faststart -pix_fmt yuv420p -an target/waldmuseum.mp4
```

Die [offenen Anschlüsse und Gates](anschluss.md) liegen beim jeweiligen Besitzer der Laufzeit. E199–E201 bleiben im historischen Konzeptregal. Für E250 fehlen unter anderem die integrierte Weg- und Sichtprüfung mit Hindernissen, die produktive Bindung an das gemeinsame Weltprofil sowie der Nachweis auf zwei Rechnern.
