# E155 · Native Vorher/Nachher-Teilabnahme

**PASS (Teilaufgabe Bildvergleich, 27.12.2026).** Sechs native A/B-Paare auf RTX 5080, Windows 11, Vulkan. Der koordinierende Hauptagent hat die sechs Paare visuell kontrolliert und angenommen. Diese Teilabnahme ersetzt weder die durchgehende Spielroute vom Menü über den tatsächlichen Kauf zur Probefahrt, noch den separaten bewegten Material-, Animations- und Tonnachweis.

## Sichtbelege

| Szene | 1280 × 720 | 2520 × 1080 |
|---|---|---|
| Hauptmenü, Fokus Solo | [A/B](menu-e145-1280x720-AB.jpg) | [A/B](menu-e145-2520x1080-AB.jpg) |
| Mobiler Werkzeugkatalog | [A/B](shop-1280x720-AB.jpg) | [A/B](shop-2520x1080-AB.jpg) |
| Hangartor aus identischem E153-Testspielstand | [A/B](station-paired-1280x720-AB.jpg) | [A/B](station-paired-2520x1080-AB.jpg) |

Im Hauptmenü erscheint der Heizroboter im Header und der ausgewählte Einstieg hat eine eigene kleine Illustration. Der Werkzeugkatalog ist wesentlich kompakter; deutliche, farblich abgestimmte Illustrationen unterscheiden Werkzeuge. Die untere, teilweise sichtbare Karte bei 720p liegt sauber an der Scrollkante; der Bedienhinweis bleibt vollständig im eigenen Footer. Vor dem Hangartor sind Riffelblech, Materialübergänge und gelbe Warnlinien bei unveränderter Geometrie sichtbar. Der 720p-HUD überschneidet sich links unten nicht mehr. Die [Shopdetails](shop-2520x1080-detail.jpg) und [Materialdetails](station-paired-2520x1080-detail.jpg) zeigen unveränderte Pixel-Crops (1:1, ohne Registrierung oder Skalierung) aus den Ultrawide-Originalen.

Alle A/B-Platten verwenden ausschließlich Bevy-Fensterscreenshots, ohne Farbkorrektur, Kamera-Registrierung oder nachträglich eingebaute Grafik. Die vollflächigen Ansichten sind nur gleichmäßig verkleinert und als JPEG abgelegt. Die unkomprimierten nativen PNG-Originale verbleiben außerhalb des Git-Repositories.

## Herkunft und Vergleichbarkeit

- Vorher: vorhandene historische native EXE SHA256 `75e2527bb0d02756cde239b84b93cc6949967b7d3bef046f225a55243d5ae02f`, kompiliert aus dem Stand mit Git-Revision `a0a6e4916c89e4813bd249893b50b799154ee527`. Historischer Asset-Git-Tree `3e658967e5f90011730aa2d6117e894fe1785a42`. 465 Dateien, 65.970.856 Bytes, jede Datei gegen ihr Git-Blob und den SHA256 im [Baseline-Manifest](baseline-manifest.json) geprüft. Das historische Programm verwendet seine historischen Assets, nicht den neuen Kit-Stand.
- Nachher: eingefrorener **integrierter R1-Build**, SHA256 `13339628ef27f05fbdbb9c9a0b99e92447723dd6ed6312736c587ae3517c2581`, Build-Basis `3a4da172535e1559d0d006f2b558f87632e2da8f` plus E155-Review-Erweiterung. Asset-Git-Tree `0568feb43388c8d4403d6913464cbd6f752da75f`, keine uncommitteten Asset-Dateien des Worktrees. Die getrennte Route-Abnahme darf einen späteren Build/Hash verwenden. Diese Aufnahmen sind ausdrücklich kein R2-Build.
- Hangartor: byte-identischer, eigens für E153 erzeugter isolierter Testspielstand `fixture-station.eis`, SHA256 `44c050fbe460a590e708b17608e20448736fa5ddeaf993e827c0aeee5a90421b`. Native Logs bestätigen den echten Ladepfad für alle vier Station-Aufnahmen. Kein Spielstand des Benutzers, kein Export eines Profils ins Repository.
- Dieselben Aufnahmefälle und physischen Auflösungen. Windows-Skalierung 150 %: logisch 853 × 480 bzw. 1680 × 720. Menü und Shop nach 520 Spiel-Frames; Hangartor nach 1600. Im Shop wurde vor und nach dem Update derselbe Menü-/Tab-/Kontostand durch unabhängige frische Solo-Starts hergestellt; **kein** identischer Weltseed unterstellt.
- Hangar-Pixelvergleich: fünf feste Geometriemerkmale (beide Deckenlampen, Lampe am rechten Pfosten, Geländerabschluss an der Rampe, vordere rechte Geländerstrebe) je Auflösung. Der Vergleich benutzt normalisierte Korrelation im Gradientenbild mit lokal begrenzter Suche in nativen Pixelkoordinaten. Alle zehn Merkmalspaare haben `dx=0`, `dy=0`; Korrelationswerte 0,9862 bis 1,0000. Diese Übereinstimmung und die Sichtkontrolle bestätigen den identischen Hangar-Kameraausschnitt, ohne eine Pixelidentität der veredelten Materialien zu behaupten. Kein Warping und kein Ausgleich nach dem Rendern.

## Native Logs, SHA und Laufwerte

- [Vorher-Summary](before-summary.json) · [Nachher-Summary](after-summary.json) · [Capture-Audit mit Original-PNG-SHAs und Merkmalen](capture-audit.json)
- [Native Laufprotokolle](native-logs/) für alle zwölf echten Aufnahmen. Alle Prozesse Exit 0; die Aufnahmen wurden auf tatsächliche Pixelmaße und nichtleere Bilder geprüft.
- In den Protokollen kommt systembedingt ein fehlender Epic-Online-Services-Overlay-Layer vor. Die eigentliche native Vulkan-GPU wurde korrekt erkannt, die Screenshots vollständig gespeichert; keine Spiel-Panics oder Asset-Ladefehler im Review. Erkennbar sind im R1 die berechneten Mips der PBR-Trim-Sheets und die nativen E147-/E149-UI-Ereignisse.

| Fall | Vorher p50 / p95 (ms) | R1 p50 / p95 (ms) |
|---|---:|---:|
| Menü 720p | 4,170 / 4,737 | 4,044 / 9,731 |
| Werkzeugshop 720p | 4,168 / 4,569 | 4,164 / 4,838 |
| Hangartor 720p | 4,157 / 4,682 | 4,158 / 4,724 |
| Menü Ultrawide | 4,166 / 4,737 | 4,161 / 8,433 |
| Werkzeugshop Ultrawide | 4,160 / 4,840 | 4,107 / 7,527 |
| Hangartor Ultrawide | 4,165 / 4,668 | 4,146 / 5,226 |

Nur beobachtete Framezeiten der Screenshot-Läufe, kein normierter Performance-Benchmark. Der R1-Menülauf 720p schrieb zusätzlich 60 native Animationsframes während der Messung; dieser I/O-Effekt muss beim Vergleich berücksichtigt werden. Separater Bewegungs-/Tonreview für Interaktionen bleibt erforderlich.

## Tatsächlicher Reproduktionsweg

Die drei benutzten Python-Skripte sind hier anbei. Der R1-Runner enthält zusätzlich nur die Menü-Bewegungsserie in einem frischen Unterordner. Python mit Pillow; für den CPU-Vergleich zusätzlich numpy und scipy. Nur mit GPU-Freigabe, externen frischen Testverzeichnissen, ohne laufende Nutzersitzung. Der historische Assetordner muss exakt das Assetmanifest enthalten. Ohne verfügbaren historischen EXE/Asset-Stand oder den isolierten E153-Originaltestspielstand keinen Vergleich als diesen Original-A/B bezeichnen.

Reproduktion der sechs tatsächlich ausgeführten Vorher- und sechs Nachher-Captures sowie des CPU-Paarvergleichs (identische Skripte und verwendete Aufnahmeparameter; nicht benutzte Nachher-Argumente beim Vorher-Lauf hier einheitlich auf R1 gesetzt). Bei Wiederholung frische Ausgabeordner statt der vorhandenen verwenden:
```powershell
$root='C:\dev\eisplanet-graphics-target'
$prep="$root\prep-e155"
$before="$root\baseline\eisplanet.exe"
$oldAssets="$prep\before-original-assets-verified"
$after="$root\build-e155\eisplanet-e155-r1.exe"
$save="$root\proof-e153-r4\fixture-station.eis"

python -B "$prep\proof_e155.py" --side before --before-exe "$before" --before-cwd "$oldAssets" --after-exe "$after" --after-cwd C:\dev\eisplanet-e155 --paired-save "$save" --out "$root\proof-e155-before-27a"
python -B "$prep\proof_e155_27a.py" --side after --before-exe "$before" --before-cwd "$oldAssets" --after-exe "$after" --after-cwd C:\dev\eisplanet-e155 --paired-save "$save" --out "$root\proof-e155-after-27a"
python -B "$prep\compare_native_pair.py" "$root\proof-e155-before-27a" "$root\proof-e155-after-27a" "$root\proof-e155-pairs-27a" --expected-after-sha 13339628ef27f05fbdbb9c9a0b99e92447723dd6ed6312736c587ae3517c2581
```
Beim Vorher-Lauf benötigt der Skriptparser die Nachher-Argumente, deren Prüfung und Nutzung entfallen bei `--side before`. Für die Reproduktion ist der ursprüngliche Ablauf beibehalten, nicht auf den späteren Route-Build umetikettiert. Mit `--dry-run` lässt sich der vorbereitete Pfad/Hash-Prüfschritt ohne Spielstart abfragen. `pack_native_details.py` reproduziert die beiden hier zusätzlich abgelegten 1:1-Detailplatten aus diesen beiden nativen Aufnahmeverzeichnissen.

Das [Dateimanifest](archive-hashes.json) enthält SHA256 der kanonischen Git-Blobbytes für die in dieser Belegkopie enthaltenen Dateien (bei Textdateien LF; Windows-Checkout kann CRLF verwenden) (außer dem Manifest selbst). Original-PNGs, vollständige Einzelbilder, Menüsequenz, ausführbare Dateien, Spielstände und Profile werden **nicht** eingecheckt.
