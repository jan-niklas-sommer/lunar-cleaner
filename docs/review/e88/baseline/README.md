# Aufnahme vor E75/E76

Basis 9f55341, Bevy 0.20 tatsächlich ausgeführt, RTX 2070 SUPER. Opt-in `EISPLANET_REVIEW_CASE=join-invalid` setzt den Textfeldfokus und löst Enter über Bevy KeyboardInput aus. Kein externer Verbindungsversuch (leere Eingaben). Fokus bleibt erhalten und der Fehler sichtbar. `focus-tab` sendet drei Tab-Press/Release-Paare; ohne Initialfokus bleibt der Fokus leer, damit konkreter Verbesserungsbedarf. Kein physischer Mausnachweis. Keine persönliche Speicherung.

| Szene | Auflösung | Median ms | P95 ms | Fokus |
|---|---:|---:|---:|---|
| Leerer Beitritt | 1280 × 720 | 13.334 | 13.968 | Adresse |
| Leerer Beitritt | 2560 × 1080 | 16.607 | 18.682 | Adresse |
| Tab-Navigation | 1280 × 720 | 13.321 | 13.929 | keiner |
| Tab-Navigation | 2560 × 1080 | 13.310 | 14.657 | keiner |

Gemessen über Render-Frames 21–100 inklusive tatsächlicher Present-Zeit (nicht GPU-Timer); Einzelmessung, keine Wartezeit durch manuelle Bedienung. Baseline sichtbar: textlastige Hierarchie, schmale Standardform, starre Rechtecke, keine räumliche Station. Wiederholung nach Integration notwendig.