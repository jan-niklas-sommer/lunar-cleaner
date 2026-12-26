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
| Hände/Werkzeuge E72 | 28/28 echte isolierte Laufpfade, Crew-Ansichten teils synthetischer Partner; Wechsel/Hits | einzelne Nahkontakt- und FX-Korrekturen nochmal sichtbar prüfen, Menschen/zweite echte Perspektive |
| Fahrzeuge E73/E85 | fünf Modelle, Fahrer-/Cockpit-/Helfer-Assets, technische Antriebs- und Festticktests, tatsächliche Unimog-Arbeit und Cessna-Flug aus E70/E71 | komplette Flotte gemeinsam im finalen Spielstand, alle Kamera-/Fahrer-/Helferwechsel, Fugen und Lastwechsel |
| Roboter und Versorgung E74/E54 | acht echte Bevy-Modellimporte, technische Fluss-/Arbeits- und Kontaktprüfungen | zusammenhängende Maschinenrunde mit sichtbarem Durchfluss, LOD und realer Breite |
| Jetpack E83/E84 | tatsächlicher Ego-/Partner-Review Zündung, Schubende, Landung, Verbrauch und Bodenerholung; Host-/Save-/Rejoin-Regressionsprüfungen | reale zwei Spieler gleichzeitig, körperliche/visuelle Rückmeldung, hörbare Schubübergänge |
| Audio E79/E86/E87 | 108 validierte WAV-Quellen, echte Getriebetelemetrie statt Parallelgetriebe, Loop-/Cue-/Mixerregressionen | freiwilliger Hörer, synchron beide Perspektiven mit Ton, gleichlaut A/B, fehlende hörbare Aussetzer nicht aus PCM-Daten ableiten |
| Save/E80/E90 | alte v1-/v2-Saves nach v3 von Hauptagent tatsächlich geladen/neu gespeichert; bestehende Weltmaße und Fortschritt über Migrationstests; reale Schmelzmasken alt/neu und E90-Rejoin geprüft | regulärer externer Host-Save, Spielabbruch und echter Wiederbeitritt aus beiden Perspektiven |
| Last/Performance E90/E30 | identische CPU-Lastprobe 90 Ticks/28 Spuren, reale Start-/RAM-Baseline sowie aktuelle Solo-/Koop-Framezeitmesspunkte | gleicher fortgeschrittener Spielstand, dieselbe volle Flotte, GPU-Framezeit und Audioaussetzer im externen Koop direkt vorher/nachher |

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
