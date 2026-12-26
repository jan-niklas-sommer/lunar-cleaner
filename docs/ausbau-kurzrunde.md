# E61 – Erste Ausbaurunde: technischer Prüfstand

Stand 26.12.2026. **Offen:** tatsächliche unbeaufsichtigte Zwei-Spieler-Kurzrunde mit Standardwerten.

## Ausgeführt
- Echte Bevy-GPU-Menübilder bei 1280 × 720 und 2560 × 1080 (siehe ausbau-bilder).
- Finaler Solo-Demo-Start, Exit 0; Screenshot zeigt Atemwerkzeug, nächste Kaufstufe Feuerstein und Stahl sowie Kaufhinweis. Die Demo beginnt absichtlich kurz vor Feldabschluss, sie ist keine normale Progression.
- Automatisierte normale Atemeinnahmen, erster Kauf, gemeinsam geführter Bestand und Fortschritt bis zu allen 14 Werkzeugen.
- Lokaler WebSocket-Host/Gast-Regressionslauf mit Springen, Snapshot und Wiedereintritt. Kein externer Tunnel und keine zwei physischen Geräte.

## Noch auszuführen
1. Neues normales Spiel vom Hauptmenü starten, Gast mit Einladungsdaten verbinden.
2. Beide ohne Hinweise springen, Eis anhauchen, erstes Werkzeug kaufen und erkennen. Zeit ab Start bis Kauf protokollieren (noch nicht gemessen).
3. Bedienhürden und fehlendes Feedback E33–E39, E49–E51 sowie E58–E59 zuordnen.