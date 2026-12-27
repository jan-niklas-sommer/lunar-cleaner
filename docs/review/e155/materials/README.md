# E155 – Werkstoff-Nachprüfung im integrierten R2-Build (27.12.2026)

**PASS dieser gezielten Regression, nicht alleinige Abnahme des E155-Rundgangs.** Native 1920 × 1080, Vulkan, DPI 1,5, identischer Review-Weltseed 20261226. Tatsächlicher --solo-Lauf mit Partner-Spielaktionen (kein externer Multiplayer-Test), getrennt vom durchgängigen Tor-Rundgang. Binär-SHA256 baa40ae734ab8a6fddbe05e82c8eac444cae0ff1435578cf3cc0a6a35aefe568. Isoliertes QA-Profil, keine Spielerstände/Caches gelöscht.

## E150/E151/E154 CPU-/Assetprüfung
* Gemeinsamer E150-Trim: 4 gemappte Brennerbauteile, orthogonale Tangenten/UV-Guards; max. Anisotropie 1,458; gemeinsame Materialinstanz.
* E151: 19 unveränderte GLBs, 148 UV-Primitives / 9.450 gemappte Dreiecke, max. lokale Anisotropie 1,274; vier 512er Maps, fünf Mips ohne Zeilenüberlauf; Emission nur in Linsenbändern.
* Die zehn E154-Fahrzeug-GLBs behalten die originalen Dreieckspositionen, UVs, Normalen und Materialfaktoren. Semantische Frostflächenabweichung Full/LOD orientierungsgewichtet 0,16–3,81 %, 16 zusätzliche Materialgruppen insgesamt.
* Wear-Sheet: exakt reproduzierte 512²-RGBA8-Unorm-Maske mit 10 Mips, 1.398.100 Bytes; SHA256 f2ee211132c393cf8011a24f2ee9bc67c9ab93ec9adbcd0cb0bb9c428017b4b9. Generator --check meldet auf Windows ausschließlich den CRLF-Checkout der JSON-Metrik; LF-Git-Blob und JSON-Inhalt stimmen exakt. Finaler WESL-LF-SHA 05da929ba180d9d69029d83a47a154bb9bbcf44120323bba4494cb6845983722, identisch zum akzeptierten E154-Commit. Kein Material-/Asset-Fix erforderlich.

## Brenner – sichtbare Erwärmung, Ruhephase und Wiederholung
| Zustand | Heat-Tag max. | Warme Originalpixel in fester ROI |
| --- | ---: | ---: |
| [Kalt](heat/phase-cold.jpg) | 0 | 0 |
| [Aktiv](heat/phase-sustained.jpg) | 255 | 107 |
| [Freigabe](heat/phase-release.jpg) | 252 | 106 |
| [Abgekühlt](heat/phase-cooled.jpg) | 0 | 0 |
| [Erneut aktiv](heat/phase-reheated.jpg) | 255 | 107 |
| [Nach Wechsel](heat/phase-switched_cold.jpg) | 0 | 0 |
| [Neu gewählt](heat/phase-reselected_cold.jpg) | 0 | 0 |

Sichtprüfung: warme Farbe an Metalllippe, nach Ende der Flamme kurz erhalten, verschwindet und kehrt beim erneuten Einsatz zurück. Keine sichtbare neu eingeführte Doppelgeometrie, keine überfärbte Figur. Ausgeschlossene Heat/Frost/Wet-Tags, übertragene Restglut beim Wechsel und Partikel-Materialkopien je 0. [Echte Bewegung](heat/native-motion.mp4) aus 230 nativen Captureframes mit Original-Zeitabständen, ca. 9,94 s; decodiert fehlerfrei. [QA](heat-qa.json) und [rohe Phasen/Zustände](heat/report.json). Feste unveränderte ROI x765..819/y535..589, R>G+20, R>B+30, R>90; originale PNG-Ausschnitte verlustfrei archiviert. Historischer E154 OFF-Release war 0, ON 107; kein erneuter R2-OFF-Brennerlauf behauptet.

## Station – Frost OFF/ON
[OFF](roof-off/phase-station_cold.jpg) / [ON](roof-on/phase-station_cold.jpg): dieselbe Dachkamera, eigenes natives ON/OFF-Paar. Glatte Metallfelder werden durch dezente körnige Froststruktur ergänzt; Fugen und Silhouette bleiben. Kein zusätzlicher Frostfilm an Geländer oder Innenboden sichtbar. OFF Frost/Cache/Atlas 0; ON Frosttag 209, 1 berechtigte Fläche/1 Cache/1 Atlas; ausgeschlossene Tags 0. Primäre Dach-ROI RGB-MAE 3,558/255, Boden 0,339/255, Rampe 0,615/255; getrennte echte Läufe haben zeitabhängige kleine Beleuchtungsunterschiede. Keine pixelgenaue Gleichheit außerhalb des Dachs behauptet. [Messwerte](roof-qa.json). Der E154-Innenraumvergleich bleibt historischer separater Nachweis.

## Erster sichtbarer Einsatz vs. unmittelbare Wiederholung
Beide in demselben Prozess, nach bereit gemeldeter Kaltphase, ohne Cache-Löschung. Zeitdifferenzen echter Time<Real>-Marker über jeweils 1–3 Frames (also Gruppenmittel), Capture-/Logging-Aufwand enthalten. Fenster um erste beobachtete Aktivierung laut [Timing](timing.json):
| Bereich | Erster Einsatz Median / max. Gruppenmittel in ms | Wiederholung Median / max. Gruppenmittel in ms |
| --- | ---: | ---: |
| Kurz davor | 13,889 / 15,121 | 13,554 / 26,753 |
| Aktivierung | 14,891 / 18,335 | 14,313 / 16,560 |
| Stabiler Bereich | 14,693 / 15,999 | 14,772 / 22,872 |

Ca. 68 Frames/s als reine inverse Median-Gruppenrate unter Capture-Last. Keine ausgeprägte, eindeutig erste-use-spezifische Blockade in diesen Fenstern erkennbar. Bevy-Momentaufnahmen in heat/stderr.log.gz; kein isolierter Shader-Kompilierungsbenchmark, kein individueller p99, kein Garant für andere PCs. Früheres echtes E154-GPU-A/B (p50 OFF 1,230 ms / ON 1,384 ms) bleibt eigener historischer Beleg, hier nicht erneut gemessen.

## Provenienz
Alle JPGs sind nur platzsparende Darstellungen echter nativer Frames; ursprüngliche PNG-Hashes stehen in [MANIFEST](MANIFEST.json) und den nativen report.json. Lossless ROI aus genau diesen 1920er Source-PNGs, **nicht** aus JPG exportiert. Drei native Kurzclips, unveränderte Startdaten/Logs (gzip, ohne Userdaten), Video-Decoding erfolgreich. Vollständige ursprüngliche Sequenz-PNGs verbleiben im externen Proofverzeichnis (Manifest nennt die absoluten Pfade). Keine breitere E154-Matrix erneut gerechnet, keine fremden Dateien editiert.
