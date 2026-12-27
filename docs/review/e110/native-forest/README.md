# E110 – Tatsächliche Wald-Audio-Nativabnahme und Gastbild-Nachprüfung

Build **a1fe00d**, SHA256
`05DE33AAF2A2D8E6FE86B17CA36CFCF687FD76362FF07094F46BA86F2FA24C5A`,
Bevy 0.20.1, RTX2070 SUPER, 1280×720. [Reproduktionsweg](../forest-fixture.md).
Tatsächlicher `review_e110.ps1 -Mode Forest`: strikter Harness-PASS,
Exit 0 nach 17,17 s, echte PID-begrenzte 13,260-s Stereo-PCM-Aufnahme
44,1 kHz/16 bit, 2.339.108 B, keine Unterbrechung oder Übersteuerung.
Keine andere App, kein Mikrofon, keine Systempegeländerung. [Resultat](forest-results.json),
[echtes Ereignis-/PCM-Protokoll](forest-proof.txt).

Drei tatsächlich generierte Conifer-/Nadelwald-Trees aus Seed42, Nähe
Hex852: `pine_a` face4/642/1159, `birch_a` face4/645/1161 und
`pine_b` face4/644/1155; echte drei Masken durch E97, 492,168251147 m³
und 21049,195237507 Spielgeld ausschließlich als beschleunigte Vorbereitung
gebucht. **Vorher**: [ursprünglicher Schnee](forest-before.png), kein Waldton.
**Aktiv**: [drei echte sichtbare Bäume, Boden, Krone und Schatten](forest-active.png).
Alle drei echten Released-Tints, Ground/Sitzstatus geprüft; tatsächlicher
räumlicher Wind am Mittelpunkt der Baumanker, beobachteter positiver Gain
0,004386 und fortschreitende Sinkposition. Genau ein tatsächlicher
`forest_call_1.wav` am realen pine_a-Anker, Gain 0,029184, nach 4,553 s.
**Danach**: [realer entfernter Bodenstandpunkt](forest-away.png),
kein hängenbleibender Waldton, keine zusätzliche Masse oder Zahlung.
Alle Bilder tatsächlich betrachtet; die lokale Freilegung und drei
Bäume sind eindeutig sichtbar. Die vorbereitete Ortsverlegung ist kein
normaler Laufzeit-/Wegfindungsbeweis.

| Tatsächlich gemessenes Fenster | RMS / Peak | Spektraler Schwerpunkt |
|---|---:|---:|
| Schnee davor | −96,65 / −84,29 dBFS | 10684 Hz |
| Wind im Wald | −75,80 / −63,07 dBFS | 711 Hz |
| Einzelner Ruf | −73,43 / −52,69 dBFS | 2202 Hz |
| Weg vom Wald | −96,64 / −84,29 dBFS | 10483 Hz |

Unveränderte Original-PCM-Abschnitte: [Wind](wind-native-1.6s.wav),
[Ruf](call-native-1.6s.wav). Echte technische Mix-/Quellen-/Timingprüfung;
Pegel am ca. 18 m entfernten Randhörpunkt sind gegenüber gewöhnlichem
Werkzeug/Motor (~−40 dBFS) sehr leise. Keine vorgetäuschte subjektive
Hörbarkeit, kein subjektives Hören möglich (Audioinput nicht unterstützt).
Gegebenenfalls näheren realen Hörerstandort bzw. Mixpegel separat
gegenprüfen. Die unveränderte volle Spielaufnahme liegt in der isolierten
Review-Ausgabe `e110-native-a1fe00d-forest/forest`, Hash im Protokoll.

## E110 Gastbild-Nachprüfung – Fehler weiterhin sichtbar

Gleicher eingefrorener Build, tatsächlicher Schnee-Host/Gast/Rejoin-Lauf
mit drei echten PCM-Aufzeichnungen. Technisch alle 3 Prozess-PASS/Exit0,
5/5 Kontakte, 123/129 echte Motor+Material-Überlappungsframes, keine
Duplikate oder alte Stimmen, Scanner 2, stabiler Rejoin-Bon 6.
[Unveränderte Resultate samt tatsächlicher Camera-Probe](snow-regression-results.json).
Trotz korrigierter CPU-Bereitschaft zeigt die [echte aktive Gastaufnahme](snow-guest-active-failed.png)
bei 4 km/h aktuell keine Welt/Fahrzeugfläche, fast einfarbig dunkelblau.
`CAMERA_READY` nach 0,1515 s: tatsächlicher Augenabstand zur Oberfläche
5,37 m, veröffentlichte Render-Oberfläche 5,82 m, Ziel-Dot .99866,
Detail/ModelReady/Projektion/CPU sichtbare Meshes alle bestätigt. Das
beweist korrekte CPU-Lage, **nicht** fertige GPU-Ausgabe. [Gast-Endbild](snow-guest-final.png)
und [frischer Rejoin](snow-rejoin-final.png) zeigen wieder reale Welt.
Befund an Render-/Netz-Integration weitergegeben, kein visueller PASS
behauptet. Keine weiteren zwei Material-Neuläufe auf dem bekannten
fehlerhaften Build; die früheren drei echten [Koop-Tonbelege](../native-pair/README.md)
bleiben erhalten.
