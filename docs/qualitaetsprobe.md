# E88 — Qualitätsprobe des integrierten Spiels

**Stand 26.12.2026: softwareseitige Probe gelungen, menschliche Abnahme offen.**
Der abschließende Kandidat: 149 aktive Regressionstests bestanden, 0 fehlgeschlagen,
4 bewusst ignorierte Opt-in-Lasttests (153 insgesamt). Die folgenden Beobachtungen
stammen aus tatsächlichen Bevy-Spielprozessen und ihren Review-Logs, nicht aus
einem UI-Mockup. Andere dokumentierte Zwischenstände sind als solche bezeichnet.
Spielurteil einer unbeteiligten Person und synchrone Hörbeurteilung fehlen.

## Native Bedienung und erster Einsatz

| Geprüfter Pfad | Sichtbares Ergebnis | Beleg |
|---|---|---|
| Hauptmenü 1280 × 720 | echte Station, getrennte Solo-/Host-/Gast-Aktionen, lesbarer Fokus | [Menü](review/e88/final/menu-1280x720.png) |
| Fehlende Einladung 2560 × 1080 | natives Enter, konkrete Meldung am Adressfeld, Beitreten deaktiviert, keine geheimen Daten | [Ultrawide](review/e88/final/join-invalid-2560x1080.png) |
| Shop 1280 × 720 | echter mobiler Katalog, Gegenstände, Reichweite, Preis, Fehlbetrag und gesperrte Aktion bei 0,00 | [Shop](review/e88/final/shop-1280x720.png) |
| Karte 1280 × 720 | 4.842 offene Felder, Homebase-Marke, Legende und Restflächensuche, keine darüberliegende Spiel-HUD | [Karte](review/e88/final/map-1280x720.png) |
| Reguläre Erstanschaffung 1600 × 900 | Start im Hangar bei 0,00, Rampe, Atem auf Eis, Kauf bestätigt, Feuerstein und Stahl ausgerüstet | [Endbild](review/e88/final/first-minute-1600x900.png) |

[Originalbild-Montage](review/e88/normal-first-minute-montage.png) ·
[Zeitgestempelte Spielbildfolge (MP4)](review/e88/normal-first-minute.mp4) ·
[Aufnahme-/Samplingbericht](review/e88/normal-first-minute.md).

Der tatsächliche Normalrunde-Review verwendet native Solo-, Lauf-, Blick-,
Atem- und Kaufaktionen ohne Demo-Maske oder eingelegtes Testbudget.
Zuerst 0,00 Geld und 4.842 Felder. Es wird aus eigenem Atem-Einkommen gekauft:
35,871 s bis zur Bezahlbarkeit mit 0,30000 Geld; **36,211 s bis zur bestätigten
Freischaltung**, danach 0,00000 Geld. Das Endbild zeigt Feuerstein und Stahl
ausgerüstet. Es handelt sich um einen einzelnen skriptgesteuerten, tatsächlichen
Spieldurchlauf, nicht die Zeit eines unbeteiligten Menschen und nicht um eine
gemeinsame Zwei-Spieler-Erstanschaffung. Die Spielbildfolge beginnt kurz nach
der nativen Solo-Aktion und enthält lückenlos die erfassten Zeitstempel
bis zur Kaufbestätigung (116 tatsächliche Bilder, etwa alle 24 Spielbilder,
keine erfundenen Zwischenbilder).

## Messpunkte am finalen Kandidaten

Windows 11 Pro, Ryzen 9 3900X, RTX 2070 SUPER Vulkan, dieselbe Hardware wie
[E90](weltgroesse.md). Die Review-Logs enthalten die Framezeiten der jeweiligen
Szene; Aufnahme, Film-Sampling und parallel laufende Prozesse können sie
beeinflussen. Kein unlimitierter GPU-Benchmark und keine allgemeine Leistungs-
garantie, kein Gleichsetzen unterschiedlicher Auflösungen und Weltzustände.

| Review-Fall | Frames | p50 ms | p95 ms |
|---|---:|---:|---:|
| Menü 720p | 120 | 13,350 | 14,131 |
| Fehlerhafte Einladung Ultrawide | 120 | 13,265 | 14,127 |
| Shop 720p | 120 | 13,214 | 22,861 |
| Karte 720p | 120 | 13,269 | 14,062 |
| Normalrunde 1600 × 900 | 2801 | 13,282 | 14,382 |
| Localhost Host | 1750 | 13,336 | 14,511 |
| Localhost Gast, erster Beitritt | 320 | 13,327 | 14,120 |
| Localhost Gast, Wiedereintritt | 320 | 13,336 | 14,034 |

## Getrennte Entwicklungs- und Bewegungsszenen

**Eis:** [E70-Abnahme](abnahme/E70.md) dokumentiert echten Atemfleck (175 cm²),
fünf Meter breite Unimog-Arbeitsspur (103,15 m² echte Auszahlung) und Cessna-
Überflug. Das sind isolierte Entwicklungsszenen, keine Fortschrittszeiten der
Normalrunde. E70 ist technisch abgenommen.

**Werkzeuge:** [E72](abnahme/E72.md) enthält 28/28 erfolgreiche echte
Laufpfade (14 Werkzeugstufen × Ego und synthetischer Partner). Aktive
Treffer, neue reale Fläche, Wechsel und Loslassen nachgewiesen; Kritik an
Nahgriff, flacher Strahlform und verzögert geladenem Terrain beim Fixture-
Teleport bleibt bestehen. Finale Nachprüfung Bunsen Ego/Partner und Doppel-
brenner Ego: **3/3 echte Läufe** mit erneut bestätigten Treffern, tatsächlicher
neuer Fläche und Wechsel. [Finaler Vergleich](review/e72/final-tool-refinement.jpg)
zeigt helleren Bunsen-Kern und engeren linken Doppelgriff. Kugelige
Partikel und Extremkontakt bleiben offen. Synthetischer Partner ist nicht
mit einem menschlichen zweiten Rechner gleichzusetzen.

**Jetpack:** [E84-Bildfolge](review/e84/README.md) und E83-Regressionsprüfungen:
tatsächlicher Ego-/Partnerflug, Zündung, Ende des Schubs, Landung und
Bodenregeneration; Anfang 5,000 s Reserve, tiefste Ego-Reserve 4,133 s,
maximal 7,733 m Flughöhe. Synthetischer Partner 4,333 s und 6,333 m.
Getrennte Entwicklungsfälle mit Testbudget, keine normale
Progressionszeit. Beide tatsächlichen Flugfälle im vorhandenen Finalbuild
erneut erfolgreich (2/2), [Phasenvergleich](review/e84/flight-final-refine.jpg).
Restmangel: Partner-Frames 104/112 ohne sichtbare Plume trotz protokolliertem
Schubanteil 1,000, in 120/128 sichtbar. Kein durchgehend flackerfreier Schub
behauptet, keine Aussage zum gehörten Ton. Der zweite physische Rechner,
menschliches Erkennen der Reserve und Körper-/Tonwirkung bleiben offen.

**G-Klasse/Unimog:** [E85 reproduzierbare Kernmessungen](antrieb-abnahme.md)
zeigen alle vier Ausbaustufen je Typ, N–6-Gangfolge, Zieltempo, Bremsweg,
Rückwärtsfahrt, Teillast und Helfertempo. E70 in-game Unimog
[echte Fahrspur](review/e70/fahrspur.mp4) zeigt die tatsächliche Gang-
/Drehzahl-/Last-/Tank-/Arbeitsanzeige. [E86](abnahme/E86.md) koppelt
den echten Schaltzustand mit dem Klang; [E87](abnahme/E87.md) dokumentiert
weiteren Klang-/Tempo-Ausbau. Diese Daten und Bilder ersetzen weder eine
vollständige G-Klasse-Fahrt mit synchron aufgenommener Hörspur noch ein
subjektives Erkennen der Gangwechsel ohne visuelle Hilfe. [E73](abnahme/E73.md)
belegt sechs tatsächliche 1600×900-Solo-Fahrzeugaufnahmen aller fünf Typen
inkl. nativer Cockpitumschaltung; [G-Klasse außen](review/e73/game/g_klasse-outside.jpg)
42 km/h, Gang 6, 2541 rpm; [Cockpit](review/e73/game/g_klasse-cockpit.jpg)
16 km/h, 3→2, 2433 rpm. Die tatsächliche Instrumentenreaktion ist sichtbar;
zu dunkle Zifferblätter, lückenhafte Cessna-/Schiff-Innenlofts und
Schiff-Vorderholm verbleiben offen. Die abschließende Perspektiv-/Klangprüfung
im selben finalen Spielstand bleibt offen.

## Konkrete Kritik und Nacharbeit

- E69: alte v3-Draufsicht flach und kontrastarm. [A/B-Vergleich](bildsprache.md)
  und E70 zeigen neue Licht- und Materialtiefe; zuvor sichtbare schwebende
  Handschatten gezielt behoben. E69 hat noch keinen vollständigen
  synchronen Vergleich der aktiven Flamme am Stationstorausgang.
- E75/E76/E77: zu knappe Beschriftungen, Fokus/Scroll und abgeschnittene
  Karten-/HUD-Panels in Zwischenständen korrigiert. Finaler Screenshot
  zeigt getrennte Koop-Aktionen, klare Fehlermeldung und lesbare
  Restflächenübersicht. Review-Eingabewege sind belegt, ein fremder
  Erstnutzer wurde nicht beobachtet.
- E81: tatsächliches Ausgangsbild aus vorherigem Build führte zu
  Nacharbeit an Deckenkassetten und Arbeitsleuchten. Das neuere Menu-
  und Hangarbild zeigt leuchtende Station, Rampenausgang und freie Sicht
([Vorher/Nachher](review/e81/menu-before.jpg), [finale Station](review/e81/menu-after.jpg)).
  Eine vollständige dynamische Unterdeck-/Kontakt-/Clipping-Prüfung aller
  Betriebsfälle ist noch nicht erfolgt.
- E71: Fuß-/Flugroute mit sichtbarem Bodenkontakt und freien Korridoren,
  [Bewegungsclip](review/e71/route.mp4). Weitere echte Formationen und
  gezielter LOD-Fade aus der Ferne bleiben offen.
- E72/E84: konkrete Material-/Flammen-/Schubkritik und gezielte finale
  3/3 bzw. 2/2 Nachprobe siehe oben/Einzelberichte. Verbleibende
  Partikel-/Plumelücken und Hörbelege nicht als bestanden werten.
- E73/E74: reale Fahrzeuge und Maschinen im Finalbuild, Außen-/Cockpit-
  Sichtkritik sowie tatsächlich laufender Gas-/Energiefluss siehe
  [Qualitätsrunde](qualitaetsrunde.md); dunkle Instrumente, Innenverkleidung,
  vollständige Roboterarbeit und Partner-Freigängigkeit bleiben offen.

## Restabnahme mit Mensch

Eine bislang unbeteiligte, freiwillige Person startet am Menü, findet
Solo oder Koop, verlässt ohne Erklärung den Hangar, entdeckt Atem,
Kauf und Karte; getrennt Jetpack-Kauf, Reserve/Loslassen/Landung,
G-Klasse aus Stand mit Gangwechsel und Bremse. Zeitmarken,
Fehlbedienungen und tatsächlich gehörte Schalt-/Schubsignale festhalten.
Kein Pflichtdialog, keine mündliche Hilfestellung vor der ersten
Beobachtung. Korrektur mit derselben Szene und gleichem Pegel
wiederholen. **E88 bleibt bis dahin offen.**
