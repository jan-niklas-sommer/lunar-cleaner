# E61 – Erste Ausbaurunde: technischer Prüfstand

Stand 26.12.2026. **Offen:** tatsächliche unbeaufsichtigte Zwei-Spieler-Kurzrunde mit Standardwerten.

## Ausgeführt
- Echte Bevy-GPU-Menübilder bei 1280 × 720 und 2560 × 1080 (siehe ausbau-bilder).
- Finaler Solo-Demo-Start, Exit 0; Screenshot zeigt Atemwerkzeug, nächste Kaufstufe Feuerstein und Stahl sowie Kaufhinweis. Die Demo beginnt absichtlich kurz vor Feldabschluss, sie ist keine normale Progression.
- Automatisierte normale Atemeinnahmen, erster Kauf, gemeinsam geführter Bestand und Fortschritt bis zu allen 14 Werkzeugen.
- Lokaler WebSocket-Host/Gast-Regressionslauf mit Springen, Snapshot und Wiedereintritt. Kein externer Tunnel und keine zwei physischen Geräte.

## Noch auszuführen
1. Neues normales Spiel vom Hauptmenü starten, Gast mit Einladungsdaten verbinden.
2. Beide ohne Hinweise springen, Eis anhauchen, erstes Werkzeug kaufen und erkennen. Zeit ab Start bis Kauf protokollieren (normaler Solo-Review wurde inzwischen gemessen, siehe Nachtrag; gemeinsame Zeit noch offen).
3. Bedienhürden und fehlendes Feedback E33–E39, E49–E51 sowie E58–E59 zuordnen.

## Nachtrag: finale Qualitätsrunde, Stand 26.12.2026

Die neuere integrierte [E88-Qualitätsprobe](qualitaetsprobe.md) ergänzt
den alten Ausbau-Stand: **149 aktive Tests bestanden, vier Opt-in ignoriert**.
Der normale Solo-Pfad ist real ausgeführt: keine Demo, kein eingelegtes
Testgeld, Start bei 0,00 Geld im Hangar, Rampe hinaus, echter Atem und
reguläre bestätigte Freischaltung von Feuerstein und Stahl aus 0,30
eigener Einnahme nach **36,211 Sekunden** (ein skriptgesteuerter nativer
Eingabelauf). [Bildfolge](review/e88/normal-first-minute-montage.png),
[MP4](review/e88/normal-first-minute.mp4), [Kauf-Endbild](review/e88/final/first-minute-1600x900.png).
Diese Zeiten ersetzen keine Demo-Zeit und keine menschliche oder gemeinsame
Zwei-Spieler-Kaufzeit.

Echter lokaler Host/Guest in separaten Fenstern/Spielprozessen, Gast
trennt und zweiter Gast-Prozess verbindet sich wieder, Host bleibt
in Playing; beide Perspektiven zeigen 4.842 Felder. [Host](review/e88/final/koop-host.png),
[Gast 1](review/e88/final/koop-guest-1.png),
[Gast 2](review/e88/final/koop-guest-2.png).
Join/Rejoin ist belegt; gemeinsames normales Durchspielen bis Kauf
ohne Hinweise noch nicht. Die automatische WebSocket-Regressionsrunde
verifiziert gemeinsame Einkünfte, Abschluss und keine doppelte
Auszahlung separat. E61 bleibt bis zur freiwilligen menschlichen
Zwei-Spieler-Kurzrunde über die tatsächlich gewünschte Verbindung offen.
