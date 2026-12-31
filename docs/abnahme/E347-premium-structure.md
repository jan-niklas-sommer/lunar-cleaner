# A Little Warmer — offene Hauptmenü-Richtung (E347, E345, E351)

**Nutzer-Steering:** Die neue cineastische WIP-Komposition ohne Notizbuch wurde
als deutlich bessere Designrichtung bestätigt. Die im Chat gezeigte Studie
war ausdrücklich eine statische Komposition aus dem Original-Logo V1 und
einem früheren echten Hüttenspiel-Nachweis (homebase-leben/katze.jpg), kein
Foto des implementierten Builds. Der alte historische E347-Beleg bleibt
unverändert.

## Struktur im neuen Kandidaten

- Das echte native Home hat keine beige Notizbuchfläche, keinen
  wiederholten Stations-/Seitennummern-Header und keine Iconbank.
  Die tatsächliche menu-owned 3D-Hütte bleibt vollflächig, Katze und
  Kamin behalten ihre eigenständigen Original-Assets/Clips. Kein
  Eingriff in Spielcamera, Assets, Scene-Lifetime, Save oder Welt.
- Die Logo-Fläche im echten Home hat 28 % statt 18 % der Bildschirmhöhe
  (in breiten Ansichten), maximal 260 logische px; die normalen
  Subseiten behalten die bisherige Logo-/Buch-Aufteilung. Korrigierter
  Safe-Bereich lässt das Motiv rechts frei. Bei schmalen Fenstern
  liegt die Bedienung im unteren Bereich und die Kamera zeigt die
  Katze oben.
- Ein einziger dekorativer, nicht anklickbarer, weich auslaufender
  Lesbarkeitsfade im bestehenden Cabin-UI-Root liegt zwischen dem
  tatsächlichen Bild und Logo. Kein zusätzliches Canvas, keine
  Pointer-Sperre, kein eigener Input- oder Kamera-Owner.
- Eine einzige warme gemalte Plakette folgt dem **tatsächlichen**
  fokussierten verfügbaren Home-Button (Hover nur als Rückfall, wenn
  kein echter Home-Fokus besteht). Inaktive Bezeichnungen stehen
  ohne vollflächige Button-Karte, mit Creme-/Eis-Kontrast und Schatten.
  Behinderte/gesperrte Aktionen bleiben sichtbar und dimmbar.
  Pfeil und die Plakettenform bleiben unabhängig von bloßer Farbänderung.
  Kein vorgetäuschter Fortschritt oder Auswahlzustand.
- Exakt bestehende Aktionen Fortsetzen, Neue Welt, Runde hosten,
  Beitreten, Einstellungen, Beenden bleiben erhalten, ebenso
  Quellberechtigungen, Auswahl-/Speicherregeln, Fokuswiederherstellung
  und Tastatur-/Controller-/Maus-Aktivierung. Host/Join nicht als
  erfundene neue Multiplayer-Router zusammengelegt.
  Lokaler Koop behält seine tatsächlichen Texte, Route und Eingaberegeln.
- Logo und lesbarer Titel sind auch bei nicht vorhandener Cabin-Szene
  über die bloße Matte verfügbar. Das tatsächliche zugängliche
  Titel-/Button-Textmodell bleibt ohne visuelle Textverdopplung erhalten.
  Reale Fehler-/Busy-Hinweise und E341-Eingabesperre unverändert.
  Keine kontinuierliche Sticker-Oszillation.
- Gemeinsame Materialfamilie als Kandidat, kein stilles Aktivieren
  nicht abgenommener neuer Komponentenillustrationen. Finale
  insbesondere logo-nahe Painterly-Materialien erst nach vereinbarter
  separater tatsächlicher Gestaltung-/Native-Abnahme.

## Quell- und echte Abnahme

Nur nicht schreibender rustfmt-Parse + git diff --check; keine
Build-, CPU-/GPU-, Spiel- oder Asset-Benchmarkläufe auf Jans Rechner.
Neue Quelle enthält fokussierten/gesperrten Materialzustandstest
und Responsive-Layouttest; Tests noch nicht ausgeführt.

Lasse: integrierten Renderer unter 720p/1080p/1440p/Ultrawide sowie
schmalen Ansichten mit Maus/Pad/Tastatur prüfen. Den realen Fokuspfeil,
genau eine warme Plakette, alle sechs tatsächlich gültigen Aktionen,
Fortsetzen-/Host-/Join-Fehler, Sperrung während E341, Rückkehr und
ruhige Bewegung nachweisen. Hintergrund darf bei Lade-/Rückkehr-
Übergängen nicht schwarz/unfertig blitzen; Text muss vor tatsächlich
hellen Fenstern und warmem Kamin lesbar bleiben. Katze, Hütte und
Herd ausschließlich aus den originalen Runtime-Assets; tatsächliche
sichtbare Komposition, Bewegungsqualität und Renderkosten prüfen.
E347/E351/E352/E250 bleiben bis zur nativen Sammelabnahme offen.
