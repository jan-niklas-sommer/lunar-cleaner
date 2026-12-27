# E155 – visuelle Gesamtabnahme der frühen Grafikstrecke

**Abnahme bestanden, 27.12.2026.** Der Hauptagent hat die nativen Vergleichsbilder, die durchgehende Menü-/Kauf-/Torroute, die Stationsfahrt, Werkstoff- und UI-Belege geprüft und die Teilprotokolle zusammengeführt. E155 ist die frühe Grafikabnahme; die späteren Gestaltungsvorhaben E226/E227 und E165 werden dadurch nicht vorweggenommen.

## Reproduzierbare Buildstände

Alle integrierten Läufe auf Windows 11 / GeForce RTX 5080 mit richtig erkanntem Vulkan-Adapter. 1280 × 720 und 2520 × 1080 sind physische Bildmaße, bei 150 % Windows-Skalierung. Ausschließlich isolierte Testprofile; keine persönlichen Spielstände.

| Stand | SHA256 |
| --- | --- |
| Historischer, unveredelter Ausgangsstand `a0a6e49` mit seinen unveränderten Git-Assets | `75e2527bb0d02756cde239b84b93cc6949967b7d3bef046f225a55243d5ae02f` |
| Integrierter E155 R1, Basis `3a4da172535e1559d0d006f2b558f87632e2da8f` | `13339628ef27f05fbdbb9c9a0b99e92447723dd6ed6312736c587ae3517c2581` |
| Integrierter E155 R2, gleiche Basis | `baa40ae734ab8a6fddbe05e82c8eac444cae0ff1435578cf3cc0a6a35aefe568` |

Der Unterschied R1 → R2 betrifft ausschließlich die ausdrücklich aktivierbare Review-Route; die geprüfte Grafik-/Assetbasis ist dieselbe. Aufnahmen werden dem tatsächlich verwendeten EXE-Hash zugeordnet, nicht nachträglich als R2 umetikettiert. Die historischen 465 Assetdateien wurden einzeln gegen das [Baseline-Manifest](review/e155/pairs/baseline-manifest.json) geprüft und zusammen mit der historischen EXE separat verwendet. Die neuen Aufnahmen sind echte Spielbilder, keine Blender-/Studio-Vorschauen.

Die vollständige integrierte R2-Testsuite: **301 bestanden, 0 fehlgeschlagen, 7 ignoriert**. Zusätzlich 4 gezielte Review-Route-Tests bestanden. Native Logs melden auf diesem Rechner einen fehlenden Epic-EOS-Overlay-Layer; das Spiel rendert trotzdem erfolgreich mit Vulkan. Keine Spiel-Panics oder fehlenden Medien in den erfolgreichen hier dokumentierten Captures. Archivierte lokale Build-Logs: `C:\dev\eisplanet-graphics-target\build-e155\r2-full-tests.log` und `r2-focused-tests.log`.

## 1. Historischer Bildvergleich – PASS (R1)

[Vollständiges A/B-Protokoll](review/e155/pairs/README.md), sechs Bildpaare, zwei Detailansichten und zwölf native Laufprotokolle.

| Prüfpunkt | 720p | Ultrawide |
| --- | --- | --- |
| Hauptmenü mit Heizroboter | [Vorher/Nachher](review/e155/pairs/menu-e145-1280x720-AB.jpg) | [Vorher/Nachher](review/e155/pairs/menu-e145-2520x1080-AB.jpg) |
| Mobiler Werkzeugkatalog | [Vorher/Nachher](review/e155/pairs/shop-1280x720-AB.jpg) | [Vorher/Nachher](review/e155/pairs/shop-2520x1080-AB.jpg) |
| Hangartor aus identischem Testspielstand | [Vorher/Nachher](review/e155/pairs/station-paired-1280x720-AB.jpg) | [Vorher/Nachher](review/e155/pairs/station-paired-2520x1080-AB.jpg) |

Der Heizroboter, native Tool-Illustrationen, verbessertes Menü-/Shop-Fokusbild, kompaktere Katalogdarstellung sowie die veredelten Boden-/Warnlinienmaterialien sind im Ergebnis tatsächlich sichtbar. Der 720p-HUD überschneidet sich links unten nicht mehr. Die teilweise sichtbare zweite Shopkarte liegt an der Scrollkante, der Bedienhinweis bleibt vollständig im Footer.

Die Stationbilder verwenden exakt denselben erzeugten E153-Testspielstand (SHA256 `44c050fbe460a590e708b17608e20448736fa5ddeaf993e827c0aeee5a90421b`). Alle zehn geprüften Paar-Geometriemerkmale (je fünf bei beiden Auflösungen) haben **0 Pixel Kameraversatz** bei Korrelation 0,9862–1,0000. Beim Werkzeugshop wurde derselbe Tab/Kontostand durch unabhängige Solo-Starts hergestellt; kein identischer Weltseed unterstellt. Keine Post-Registrierung. Umfang, Framezeiten und SHA der Original-PNGs im [Capture-Audit](review/e155/pairs/capture-audit.json).

## 2. Zusammenhängende native Menü-/Kauf-/Probefahrt – PASS (R2)

Die frühere Station-/Fahrzeug-Einzelprobe wurde nicht fälschlich als Route bezeichnet. Die neue ausschließlich opt-in aktivierbare Review-Route startet im echten Hauptmenü mit Solo-Fokus, nutzt reguläre Eingabe, geht hinunter zur Eisfläche, verdient den ersten Werkzeugpreis und löst den echten Shop-Kauf `Feuerstein und Stahl` aus. Erst danach wird im markierten isolierten Testprofil für die zeitlich kompakte Fahrzeugprobe explizit **300,00** Testguthaben bis zum realen Fahrzeugpreis aufgefüllt. Der Werkzeugkauf ist ohne Testguthaben verdient. Fahrzeugkauf, Einsteigen und Fahren werden über den gewöhnlichen validierten Spielzustand ausgelöst; weder Kurs noch Kamera werden für die Fahrt durch eine sichtbare Fake-Animation ersetzt.

| Native Auflösung | Regulär verdient | Quittung Werkzeug / Fahrzeug | Tatsächliche Fahrt | Endgeschwindigkeit | Gate im Bild |
| --- | ---: | --- | ---: | ---: | --- |
| 1280 × 720 | 0,30 | 2992 / 3283 | 5,058 m | 1,869 m/s | ja |
| 2520 × 1080 | 0,30 | 2992 / 3281 | 5,058 m | 1,869 m/s | ja |

Einstieg `VehicleId(0)`, geladene reale Modelle, feiner Bodenmesh und natürliche Fahrzeugkamera sind in den Log-Zuständen beider Läufe bestätigt. Eintritt, Bewegung und Gate-Abschluss wurden gesichtet. Die Test-Runde ist kein Nachweis der realen Grind-Dauer bis zum Fahrzeug; der isolierte Top-up ist ausdrücklich nur Teil dieser Grafikabnahme. Zwei unabhängige Solo-Runden haben unterschiedliche Seeds, kein deterministischer Spielzeit- oder Multiplayer-Vergleich.

Native lokale Quelle: `C:\dev\eisplanet-graphics-target\proof-e155-route-r2\summary.json` und jeweilige Auflösungsverzeichnisse. [Vollständiges Route-Paket mit nativen Bewegungsbelegen und Tests](review/e155/route/README.md).

## 3. Langsame Fahrt über Metall und Decals / Homebase – geprüft (R1)

[Station-Paket](review/e155/station/README.md) mit zeitlich aufeinanderfolgenden nativen Frames: [720p-Fahrt](review/e155/station/flight-720p.webp), [Ultrawide-Fahrt](review/e155/station/flight-ultrawide.webp), [Ultrawide-Detail](review/e155/station/flight-ultrawide-detail.png). Je Fahrt 1050 Spiel-Frames, 127 native Abtastungen, keine synthetischen Zwischenbilder; die Aufnahmezeitfolge stammt aus der asynchronen Screenshot-Speicherung, nicht aus angenommener konstanter 30-FPS-Bildrate.

Riffel, Fugen, Schattierung und Warnstreifen folgen den tatsächlichen Decksegmenten. An den gezeigten Übergängen keine sichtbaren Z-Kämpfe oder gezogenen Texturen. Interaktive Servicelamelle mit lesbarem TOR/GATE im echten 720p-Spiel; [Bewegungsverlauf](review/e155/station/cover-motion.png) zeigt das räumliche Öffnen beim echten Anlauf. Kleingedrucktes ist in dieser Perspektive dunkel, enthält jedoch keine Spielinformation. 720p-Menü verdeckt einen Teil der Kulisse; durch separat dokumentierte direkte Playing-Ansicht und die tatsächliche 720p-Route ergänzt. Ein zusätzlicher Dach-OFF-Versuch ohne bestätigten Wear-Marker wurde ausdrücklich **nicht bewertet**.

## 4. Fahrzeuge / Cockpit – geprüft (R2, bezogen auf E152/E154)

[Fahrzeugpaket](review/e155/vehicle/README.md) mit Zustands-/Modell-/Trim-/Wetterprüfungen und [nativen Fahrt-Detailframes](review/e155/vehicle/g-klasse-kontakt.webp). G-Klasse in beiden R2-Runden tatsächlich gekauft und bestiegen. Reifen, Heckscheibe, Rückleuchten und Dachträger getrennt erkennbar, Frost auf Außenflächen; keine sichtbare mitwandernde Eisschicht auf der Heckscheibe. Keine offensichtlich springenden Boden-/Fahrzeugkontakte in diesen Testframes. R2-Route erzwingt bewusst keinen LOD-Wechsel und keinen zweiten Insassen.

10/10 Fahrzeug-GLBs unverändert zur E154-SHA-Liste. Drei CPU-Prüfläufe (Geometrie/Anker, Trim, Dachmasken/LOD) Status 0. Vollständige Innen-/Außen-/LOD-Prüfungen aus E152 und E154 referenziert das gesonderte Fahrzeugpaket. Keine neue Vollabnahme eines besetzten Beifahrersitzes oder aller LOD-Schwellen allein aus der G-Klasse-Heckperspektive.

## 5. Dynamisches Material/Wear - PASS (R2)

[Material-Nachprüfung](review/e155/materials/README.md): 19 Space-Tech-GLBs und zehn Fahrzeugmodelle gegen die angenommenen UV-, Geometrie- und Maskenregeln geprüft; Wear-Atlas reproduziert. Native Brennerfolge zeigt bei Release 106 und beim erneuten Erwärmen 107 warme Pixel an der Metalllippe, kalt und abgekühlt jeweils 0, Heat-Tags 255 → 252 → 0 → 255; geschützte/ausgeschlossene Kanäle ohne Übertrag. 230 native Captureframes, 9,94 s, fehlerfrei decodiert. [Bewegung](review/e155/materials/heat/native-motion.mp4).

Der native Dach-A/B-Vergleich (R2) zeigt Frost 0 → 209 nur auf der berechtigten Dachfläche, Fugen und Silhouette bleiben. [OFF](review/e155/materials/roof-off/phase-station_cold.jpg) · [ON](review/e155/materials/roof-on/phase-station_cold.jpg). Die frühere R1-Dach-Sondierung gilt weiterhin nicht als Nachweis. Erstnutzung und sofortige Wiederholung am selben Prozess: Median der Gruppenintervalle 14,89/14,31 ms bei Einsatz und 14,69/14,77 ms stabil unter Capture-Last. Das ist keine neue GPU-p99-Messung, kein Cold-Cache-Test; frühere E154-GPU-Messungen sind getrennt dokumentiert. Keine ausgeprägte nur-erste-Nutzung-Blockade in diesen Fenstern nachgewiesen.

## 6. UI-Animation, Interaktion, Ton - PASS (R2, technische Audioabnahme)

[UI-/Audio-Protokoll](review/e155/ui-audio/README.md): je ein realer abgelehnter und erfolgreicher Kauf mit nativer Eingabe und tatsächlicher autoritativer Quittung bei 1280 × 720 und 2520 × 1080; einmal erkannte Ablehnung und einmal Kauf pro vollständiger Prozessaufnahme, keine übersteuerten Samples oder Diskontinuitäten, Peaks -23,17 und -23,77 dBFS. Wellenform-Korrelationen Ablehnung/Kauf 0,843/0,910 bzw. 0,750/0,959. Bei reduzierter Bewegung exakt Scale 1 und Hub 0, Fokus und Schaltflächen bleiben lesbar. Keine subjektive Hörprüfung behauptet; tatsächlicher Ton liegt als Prozess-WAV und synchronisierter Clip vor, persönliche Hör-/Playtest-Eindrücke ausstehend und keine E155-Blockade. [720p](review/e155/ui-audio/normal-720/native.mp4) · [Ultrawide](review/e155/ui-audio/reduced-2520/native.mp4).

60 echte R1-Menüframes bestätigen sichtbare Heizroboteranimation; 24 Übergänge ändern mehr als 25 Pixel im Roboterbereich, Kontrollfeld höchstens 5 Pixel. [Native Posen](review/e155/ui-audio/heater-motion-native.png). Alle 19 Kauf-IDs, 460 PNG-Tiers und 80 Atlas-Zellen geprüft. Im scrollbaren 720p-Katalog ist die unterste Detailzeile der zweiten Karte erst nach Scrollen vollständig sichtbar; der Button/Quittungsfooter sind getrennt und lesbar.

## 7. Offene Anschlüsse für E165 (bewusst außerhalb von E155)

- [E165](../tickets/E165.md) erst nach seinen Abhängigkeiten E155, E160, E162, E164 durch das zuständige Team bearbeiten. Katalog-IDs aller späteren Fahrzeuge und Anbaugeräte, Forschungszweige, Technologien, Folgeplanet-Eisarten sowie Freeplay-Vorlagen automatisiert gegen native SVGs, erwartete Größen und sichtbare Zustände abgleichen. Keine generischen Platzhalter oder stillschweigend ungedeckten IDs.
- Space-Tech-, Fahrzeug- und Homebase-Trims als gemeinsame Material-/UV-Konvention (E150–E153), inklusive PBR-Kanälen, Mips, Maskengrenzen und Decalübergängen, auf höhere Stationsstufen, Panzer und Orbitanlagen übertragen. Jede Familie in echten Spielszenen bei 720p/Ultrawide und langsamer Bewegung, innen/außen sowie an relevanten LOD-Schwellen prüfen. Nicht allein Atlas-PNGs bewerten.
- Native E148-Interaktionszustände und E149-Heizroboter auf Forschung/Stationsfortschritt und insbesondere Mini-Sonnen erweitern; eindeutige Gameplay-Hinweise und barrierearme, reduzierte Bewegung erhalten. Neue Zustände im jeweiligen echten Ablauf visuell/akustisch testen.
- Spätere Controller-Ansichten, Fokusführung und Controller-UI unter realen Auswahl-/Kauf-/Freeplay-/Orbitalzuständen neu prüfen. E155-Tastatur-/Solo-Route stellt keine Controller- oder Multiplayer-Gesamtabnahme dar.
- Dynamische E154-Oberflächen an neuen Objekten und Eisarten prüfen; Schutzflächen, Belastungslimits und langlebige Materialsemantik beibehalten, keine eigenmächtigen Gameplay-/Balancingänderungen.

## 8. Separate spätere visuelle Zielrichtung

[E226](../tickets/E226.md) enthält den durch den Auftraggeber festgelegten Garden-of-the-Sea-Look als Art-Direction-Referenz: freundlich, farbenfroh, organisch und bewusst stilisiert. [E227](../tickets/E227.md) behandelt die geschlossene räumliche Eiskugel, rundes kontinuierliches Schmelzen, bereits darunter existierende Welt und lokale Transparenz/LOD. Die frühe E155-Homebase-/Fahrzeug-/UI-Abnahme belegt **weder** diese vollständige neue Zielbildqualität **noch** das spätere Volumeneis, lückenfreie organische Freilegung oder dessen Performance. Diese Tickets bleiben eigenständige spätere Arbeiten; keine Implementation im Rahmen dieser Abnahme.

**E155 abgeschlossen.** Die vorgesehenen frühen Grafik-, Material-, Interaktions- und technischen Nachweise sind erbracht. Die getrennten zukünftigen Systeme und subjektives Playtest-Feedback bleiben ausstehend. Die produktive Kernlogik, Spielbalance, Assets und Teamzuständigkeiten wurden für diesen Review-Auftrag nicht verändert; die Codeänderungen sind ausschließlich opt-in Review-Hilfen.
