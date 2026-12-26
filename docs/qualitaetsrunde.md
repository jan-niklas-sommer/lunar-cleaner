# E89 — Gemeinsame Abnahme der Qualitätsrunde

**Stand 26.12.2026: integrierter technischer Kandidat, externe/menschliche
Gesamtabnahme offen.** 149 aktive Tests erfolgreich, 0 fehlgeschlagen,
4 bewusst ignorierte Opt-in-Fälle (153 insgesamt).
[E88-Qualitätsprobe](qualitaetsprobe.md) trennt normale Progression von
Entwicklungsständen und protokolliert die echten Bildzeiten.

## Tatsächlicher lokaler Zwei-Prozess-Koop

Der abschließende Spielbuild wurde auf einem Windows-PC in voneinander
getrennten laufenden Bevy-Prozessen als Host und Gast über echten lokalen
WebSocket gestartet. Kein In-Memory-Mock, kein externer Tunnel. Eine
temporäre lokale Einladung diente nur zum Test; keine Adresse oder Codes
in diesen Belegen. Aus dem Review-Log (UTC):

| Beobachtung | Zeit |
|---|---|
| Host in Playing, Connected, 2 Spieler | 19:21:20,909 |
| Gast-Prozess 1 in Playing, Connected, 2 Spieler | 19:21:22,629 |
| Erster Gast beendet seinen Review; Host spielt weiter, Waiting, 1 Spieler | 19:21:25,710 |
| Host erneut Connected, 2 Spieler | 19:21:27,308 |
| Neuer Gast-Prozess 2 nach Beitritt Connected, 2 Spieler | 19:21:29,150 |
| Zweiter Gast beendet Review; Host bleibt in Playing, Waiting, 1 Spieler | 19:21:32,109 |

[Host im Hangar](review/e88/final/koop-host.png) ·
[Gast am Ausgang](review/e88/final/koop-guest-1.png) ·
[Gast nach Wiedereintritt](review/e88/final/koop-guest-2.png).
Die Bilder zeigen dasselbe Raster mit 4.842 Feldern, tatsächliche
Start-/Gastperspektiven, 0,00 Geld in der frischen Testrunde und den
gemeinsamen Kaufhinweis. Die zwei separaten Gast-Prozesse bestätigen
Wiedereintritt, nicht eine gemeinsam erspielte erste Anschaffung.
Diese echte lokale Verbindung darf nicht als physische 2-PC-Abnahme
oder Test über das Internet bezeichnet werden.

In den getrennten lokalen E13-/E90-WebSocket-Regressionsprüfungen wurde
realer gemeinsamer Schmelzfortschritt bis zum Feldabschluss erzeugt,
Auszahlung genau einmal verifiziert, Snapshot der Teilmaske und
Kontostand einschließlich Bonus nach dem Wiedereintritt verglichen.
[Weltgröße](weltgroesse.md) belegt bitgleiche Geometrie, auch wenn der
Gast andere lokale Konfigurationen hatte. Neue Weltwerte verändern
gespeicherte Geometrie nicht. Die tatsächliche große Karte:
[4.842 Felder](review/e88/final/map-1280x720.png).

## Abnahmematrix: tatsächlich nachgewiesen und noch offen

| Bereich | Technischer oder tatsächlicher Nachweis | Rest vor menschlicher Gesamtfreigabe |
|---|---|---|
| Menü, Koop-Einladung, Shop, Karte | echte finale native GUI-Aufnahmen bei 720p und Ultrawide, korrigierbare Fehlermeldung; lokaler 2-Prozess-Join/Rejoin | unbeteiligter Nutzer, externer Tunnel mit zwei physischen Geräten |
| Start, Rampe, Heimweg/E80 | echter Normalrunde-Weg, Host/Gast/Gast-Rejoin-Bilder; Tests für getrennte Spawnpunkte, Rampe in beide Richtungen, Unterdeck, Altspielstand und belegten Anker | beide Menschen verlassen spontan die Basis, gezielte späte Route unter der Basis |
| Erste Anschaffung | tatsächliche normale Solo-Runde, 36,211 s bis Kauf, kein Testbudget; E13/E90/E61 technische gemeinsame Ökonomie | gemeinsam regulär kaufen und Werkzeugswechsel erkennen; keine zeitliche oder subjektive Gleichsetzung mit Solo |
| Eis E70/E90, Restflächen und Sieg | echte Atem-/5-m-Fahrspur-/Überflug-Clips, 98-%-Abschluss gezielt genau eines Feldes, Endspiel-Fixture 4841/4842 offen→letztes reales Feld→Sieg, einmaliger Bonus | reale späte Session mit Maschinen und allerletzter Stelle unter der Basis |
| Gelände E71 | drei eigene Formationen/LOD; echte 48,53-m-Fußroute und Cessna-Nachweis bis 27 m/108 km/h | gezielter LOD-Übergang in tatsächlicher Bewegung, die übrigen Motive, beide Perspektiven |
| Hände/Werkzeuge E72 | 28/28 echte isolierte Laufpfade; finale Nachprobe Bunsen Ego/Partner und Doppelbrenner Ego 3/3 erneut grün, [Bildvergleich](review/e72/final-tool-refinement.jpg) | Extremkontakt, Kugelpartikel, Atemhauch und echte zweite Perspektive/Ton |
| Fahrzeuge E73/E85 | sechs echte [Solo-Aufnahmen aller fünf Fahrzeuge](abnahme/E73.md), 1600×900, native Cockpitumschaltung, tatsächliche Telemetrie/Arbeit; zusätzlich Antriebs-/Festticktests und E70/E71 | dunkle Instrumente, Cessna-/Schiff-Innenlofts, Holm und Wunsch-/Ist-Anzeige, komplette gemeinsame Flotte, Fahrerwechsel/LOD |
| Roboter und Versorgung E74/E54 | drei echte 601-Frame-Solo-Netzläufe; GasFlow {1,4,7}, SolarFlow {5,6}; verbundener Speicher 0→0,411111 kWh vs isoliert 0; echter Hovercraft-Helfer, [Netz](abnahme/E74-live-network.jpg), [Helfer](abnahme/E74-live-helper.jpg), [Speicher](abnahme/E74-live-battery.jpg) | beide Roboter gekauft, aber noch nicht arbeitend; Akkuabgabe, Freigängigkeit, gemeinsame Maschinenrunde/LOD |
| Jetpack E83/E84 | Ego/Partner nach visueller Korrektur 2/2 im finalen Build erneut erfolgreich, Zündung/Schubende/Landung/Reserve [sichtbar/protokolliert](review/e84/flight-final-refine.jpg); technische Host-/Save-/Rejoin-Regressionsprüfung | Partner-Plume Frames 104/112 fehlt trotz Schub 1,000; reale zwei Spieler, reduzierter Kameramodus, Sitzwechsel, hörbarer Schub |
| Audio E79/E86/E87 | 108 validierte WAV-Quellen, echte Getriebetelemetrie statt Parallelgetriebe, Loop-/Cue-/Mixerregressionen | freiwilliger Hörer, synchron beide Perspektiven mit Ton, gleichlaut A/B, fehlende hörbare Aussetzer nicht aus PCM-Daten ableiten |
| Save/E80/E90 | alte v1-/v2-Saves nach v3 von Hauptagent tatsächlich geladen/neu gespeichert; bestehende Weltmaße und Fortschritt über Migrationstests; reale Schmelzmasken alt/neu und E90-Rejoin geprüft | regulärer externer Host-Save, Spielabbruch und echter Wiederbeitritt aus beiden Perspektiven |
| Last/Performance E90/E30 | identische CPU-Lastprobe 90 Ticks/28 Spuren, reale Start-/RAM-Baseline sowie aktuelle Solo-/Koop-Framezeitmesspunkte | gleicher fortgeschrittener Spielstand, dieselbe volle Flotte, GPU-Framezeit und Audioaussetzer im externen Koop direkt vorher/nachher |

Fahrzeug-Sichtkritik: [G-Klasse außen](review/e73/game/g_klasse-outside.jpg)
42 km/h/Gang 6 und [G-Cockpit](review/e73/game/g_klasse-cockpit.jpg)
16 km/h/Schaltwechsel 3→2; [Cessna](review/e73/game/cessna-cockpit.jpg),
[Unimog](review/e73/game/unimog-cockpit.jpg),
[Hovercraft](review/e73/game/hovercraft-cockpit.jpg),
[Raumschiff](review/e73/game/raumschiff-cockpit.jpg) tatsächlich gefahren.
Echte Aufarbeitung der dunklen Instrumentenziffern, lückenhaften Innenlofts
und des vorderen Schiffholms samt erneuter dynamischer GPU-Prüfung bleibt offen.
E74 zeigt in denselben realen Netzläufen tatsächliche Leitungen, Helfersitz,
Solar- und Gasfluss. Beide Roboter gekauft, jedoch im beobachteten Zeitraum
noch nicht arbeitend; keine vollständige aktive Roboterabnahme behaupten.

Ein Sieg-Fixture mit realem letztem Treffer und reproduzierbarer Auszahlung
ist kein gespielt erreichter Langzeit-Sieg. Ein technischer Mixer-/PCM-
Test und ein stummer GPU-Clip sind **kein tatsächlich gehörtes Ergebnis**.

## Vergleich und Pflichtprogramm

E90 vergleicht dieselbe alte v3 EXE mit den vier TOML-Varianten und
denselben 90-Tick-Eispfad; [Bildsprache](bildsprache.md) enthält E69s
identisches Vorher/Nachher in der Lichtprobe, E70 denselben Spielbuild
mit beiden Shadern. [E88](qualitaetsprobe.md) nennt die aktuellen
Framezeitwerte der separaten Review-Fälle. Für E89 fehlt noch der
unmittelbare Vergleich derselben fortgeschrittenen Koop-Welt
vorher/nachher bei voller Flotte mit tatsächlicher Audioaufzeichnung.
Kein künstlicher Vergleich der unterschiedlichen Start-/Lastfälle.

1. Zwei Menschen an zwei getrennten Rechnern, einmalige private Einladung
   über den vorgesehenen Tunnel; Host und Gast filmen/Hörspur aufnehmen.
2. Regulärer Start, gleichzeitig Rampe hinaus und zurück, springen und
   am gleichen Feld arbeiten, ohne Erklärung ersten Kauf finden,
   Fortschrittszeiten und Fehlbedienungen beider notieren. Geld, Gas und
   Feldstatus müssen übereinstimmen.
3. Separater gekennzeichneter, fortgeschrittener Spielstand mit voller
   Flotte, tatsächlichen bewegten Anschlüssen und Arbeitsbreiten,
   Jetpack-Reserve, Fahrer-/Helfer-/Kamerawechseln, Pings und Versorgung.
   Einen gezielten letzten Eisrest unter der Basis suchen/erreichen und
   letzten Feldabschluss auslösen. Keine versteckten Hilfsboni.
4. Save beim Host, Gast verlassen/wieder beitreten; gleiche Feldmasken,
   bezahlte Boni, Gebäude, Positionen, Fahrzeugzustand und Geräusche.
   Abbruch während Schub oder Arbeit, dann normale Fortsetzung.
5. Mit denselben Szenen und gleicher Lautheit Audio-/Framevergleich,
   synchron aus beiden Perspektiven. Freiwilliger Hörer beurteilt
   tatsächliche Motor-/Gang-/Schalt-, Schub-, Wind- und UI-Signale ohne
   Erklärung. Zusätzlich Modellkontakt, Clipping und LOD prüfen.
   Auffälligkeiten mit Zeitstempel, Repro und Korrektur dokumentieren.

**Keine Freigabe durch automatisierte Tests allein. E89 (wie E61, E62
und E88) bleibt offen.** Die wiederverwendbaren Teilnachweise aktualisieren
[die Kurzrunde](ausbau-kurzrunde.md) und [Ausbauabnahme](ausbau-abnahme.md);
sie schließen die externe Prüfung nicht.

## Nachrunde auf Bevy 0.20.1 – 26.12.2026

Nach dem separat geprüften E91-Schritt 1 wurden sechs isolierte Kernteam-Nachbesserungen zusammengeführt. Der finale normal kompilierte Spielstand stammt aus Integrationscommit `66831af` (Bevy exakt 0.20.1, unveränderter Lunex-Pin). SHA-256 der EXE: `A3DE9C539B0C3C0738F326C7A1C2D7B80847FBFE9453A660D862B551D85BCA85`. Der Cargo-Check und die vollständige Suite wurden danach tatsächlich ausgeführt: 157 Tests entdeckt, **153 bestanden, 0 fehlgeschlagen, 4 ignoriert**. Die unterschiedlichen eingefrorenen Prüfbuilds A/B/C und deren exakte Hashes sind in den einzelnen Belegen ausgewiesen. Änderungen zwischen C und D beschränkten sich auf den ausdrücklich aktivierten Robotersicht-Review sowie Dokumentation; kein neues Produktionsbalancing.

- [E69: Lesbarkeit in Hangarschatten](review/e69/hand-polish-ab.jpg): lokales Material-A/B, sRGB-Luma der Handregion 5,87 → 24,02, Weltbeleuchtung praktisch unverändert. Gemeinsame Flammenszene direkt am warmen Ausgang bleibt offen.
- [E71: LOD-Bewegungsbelege](review/e71/lod/): 18/18 tatsächlich sichtbare Nah-/Überblend-/Fern-Phasen, sechs echte Fuß-/Flugrouten, drei Motive. Äußerste Fade-Grenze und beide physischen Clients noch nicht geprüft.
- [E73: Cockpit-Nachprobe](review/e73/polish/): fünf echte Fahr-/Flugszenen mit beleuchteten Anzeigen und neu eingefassten Innenverkleidungen. Der widersprüchliche Plasmatext wurde zusätzlich neutralisiert; [reale C-Sichtprobe](review/e73/polish/ship-neutral-hint.png) bei 35 km/h zeigt links Schwebemodus, rechts Spur / AUS. Kein Umbau der Arbeitslogik. Arbeitskante unter dem Schiff, beide physische Perspektiven und LOD bleiben offen.
- [E74: reale Maschinenzustände](abnahme/E74.md): beide Roboter gekauft, zugewiesen, parallel aktiv und tatsächlich Eis gelöst; vollständige Akku-Sichtprobe 150/300 kWh, 300/300 kWh, dann reale Abgabe 1.200 kW und netto fallender Akku. Die beschleunigte Vorladung war isoliert und nur für den Test; alle Bildschirmaufnahmen mit normaler Zeit. Die D-Nachprobe zeigte den kleinen Roboter am sichtbaren Untergrund arbeitend; aktiver Großroboter-Nahbeleg fehlt, da der begrenzte Hintergrundtest während des Nutzer-Spielens beendet wurde.
- [E75/E77: native Kauf-/Werkbankprüfung](abnahme/e77-polish/): Start aus normalen Einnahmen, Kauf in 35,364 s; echtes B, F, Maus, Tastatur, Scrollretention, abgelehnte Käufe und korrekt autoritativer konkurrierender Auftrag im isolierten Szenario. Kein physischer zweiter PC bei der synthetischen Konkurrenzreihenfolge. Kurzer Toast über der Kontobeschriftung, Beschriftung der Werkbank aus entgegengesetzter Richtung und akustische Neustartprüfung offen.
- [E84: Jetpack-Pipeline A/B](review/e84/pipeline-ab.jpg): zweimal realer kalter vs vorgewärmter Schub (21–23 Anfangsframes ohne fertige Pipeline gegenüber jeweils sofort sichtbarer Leuchte), gleiche Physik/Reserve je Vergleich. Paar2 Ruhezustand byteidentisch. Externe Perspektive/Hörtest offen.

Alle bestehenden Kernteam-Features und vorherigen E69–E90 Spielnachweise bleiben erhalten. Die Qualitäts-Tickets werden nicht auf erledigt gesetzt, solange eine konkrete Abnahme noch fehlt. Der Nutzer-Sandbox-Build ist davon vollständig getrennt: dort ist ausschließlich in der kopierten TOML eine hohe Startgeldsumme gesetzt, nicht im Repository. Keine fremden Studio-Verzeichnisse oder Tickets E145–E155 beziehungsweise E167–E190 geändert. E190/E191 stehen nach dem neuen Teamplan zunächst offen.
