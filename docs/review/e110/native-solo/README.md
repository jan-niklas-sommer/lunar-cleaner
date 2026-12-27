# E110 – Tatsächlicher Materialmix, native Solo-Prüfung

## Unveränderter Spielstand und Aufnahmemethode

27.12.2026, Build **b01475f**, SHA256
`9414F781A2E0858DFDCFADC1996BD6CC833315FD989598A3AFBF3684E1F6CC34`.
RTX2070 SUPER / Bevy 0.20.1, 1280×720, je 950 Bilder, Vulkan.
Drei getrennte neue isolierte Solo-Volumenrunden, Seed 42. Tatsächlich
generierte Zielsäulen; Schnee natürlich vorhanden, Gletschereis/Kristalleis
über kontrollierten, beschleunigten **real gebuchten** Abtrag freigelegt.
In der Messphase ausschließlich normale Host-Werkzeugaktionen mit
unveränderter Leistung (Atem bzw. Sturmfeuerzeug). Kein künstlicher
Audioaufruf, kein erfundener Materialbon oder direkt geschriebener Geldbetrag.

Je eigener Spiel-PID über den Windows-Prozess-Loopback der tatsächlich
laufenden Bevy-Ausgabe: 44,1 kHz, Stereo, PCM16. Keine Aufnahme anderer
Apps oder des Mikrofons, keine Änderung der Systemlautstärke/Mute.
[Originale relevante Status- und Aufnahmeprotokolle](solo-proof.txt).
Die tatsächlich abgespielten Bevy-Audiosinks wurden anhand nicht
stummgeschalteter Lautstärke und fortschreitender Position beobachtet.
Zeitstempel vom Sink und WASAPI-Start erlauben eine näherungsweise
zeitliche Zuordnung, keine exakte subframe-synchrone Messung.

| Material | Tatsächlicher Abtrag | Bestätigte Kontakte → Brüche | Aufnahme / Pegel im echten Arbeitsfenster |
|---|---:|---:|---|
| Schnee | 0,000994972 m³ / 0,049748612 Spielgeld | 5 → 5 (1-s-Atemimpuls) | 12,990 s; −49,11 dBFS RMS, −32,58 dBFS Peak |
| Gletschereis | 0,022447499 m³ / 0,673424959 Spielgeld | 126 → 1 | 13,730 s; −38,92 dBFS RMS, −29,10 dBFS Peak |
| Kristalleis | 0,000319375 m³ / 0,070262533 Spielgeld | 13 → 1 | 13,500 s; −37,85 dBFS RMS, −27,47 dBFS Peak |

Alle drei PCM-Aufnahmen enthalten das vollständige native Arbeitsfenster
(~4,2 s), echte Material-Bruch- und Kontaktschleifen sowie das reguläre
Werkzeuggeräusch. Null Clipping, null WASAPI-Discontinuities. Nach
Loslassen in den tatsächlichen Folgetakten keine AudioMeters-Stimmen
mehr; kein Maschinengewehrknacken aus 126 direkten Gletschereis-Bons.
Snow/Glacier: vollständiger Harness-PASS mit Exit 0.
Crystal: native 950-Frame-Aufnahme und ordnungsgemäßer WASAPI-END liegen
vor; die übergeordnete Serie wurde **nach** diesen Ereignissen aufgrund
einer Windows-Prozessenumerationsrace abgebrochen. Die vorhandene
Crystal-Aufnahme wurde separat erfolgreich rein offline ausgewertet;
kein nachträglich erfundener Harness-Exitcode. Der Race-Schutz wurde
anschließend auf ursprüngliche PID + Startzeit (auch nach Exit) erweitert.

## Tatsächliche Hördateien

Die drei 1,600-s-Abschnitte sind **unveränderte PCM-Frames** aus dem
echten Mix, keine aus Asset-WAVs gebaute Vorschau:

- [Schnee](snow-native-1.6s.wav)
- [Gletschereis](glacier-native-1.6s.wav)
- [Kristalleis](crystal-native-1.6s.wav)

[Anonyme Ingame-Hörprobe: 4 Sekunden je Material](blind-native-4s-each.wav)
(−23 dBFS RMS einheitlich, Gain und kurze Randfades, keine
Frequenzänderung; [Reihenfolge separat](blind-native-4s-each.order.txt)).
Die originalen unnormalisierten 44,1-kHz-Stereo-Aufnahmen liegen lokal
in der abgeschlossenen Review-Serie; deren Hashes sind in
[solo-proof.txt](solo-proof.txt) dokumentiert. Die Probe behält den
tatsächlichen Werkzeugmix, nicht nur den isolierten Materialton.

Objektive kurze erste Bruchfenster (~120 ms, Sinkzeit minus
Abspielposition, Ausrichtung näherungsweise):
Schnee 346 Hz spektraler Schwerpunkt / 0,1 % Leistung über 2,5 kHz;
Gletschereis 882 Hz / 12,1 %; Kristalleis 2202 Hz / 36,0 %.
Über den gesamten Dauerwerkzeugabschnitt liegen Gletscher/Kristall
(2162/2192 Hz) aufgrund desselben Brennergrundtons naturgemäß näher
beieinander; das ist kein Ersatz für Gegenhören.

Ein tatsächlicher PCM-Playback-Versuch im bereitgestellten
Multimedia-Tool wurde durchgeführt: dessen Ergebnis lautet ausdrücklich,
dass Audioinput nicht unterstützt wird. **Kein subjektives Hörurteil**;
die objektiven Mixdaten und die realen Hördaten sind überprüfbar.

## Native Bildkontrolle

[Schnee](snow.png) – kleine tatsächliche Atemfreilegung; nach fünf
Impulsen meldet Scanner den nun sichtbaren Übergang zu normalem Eis.
[Gletschereis](glacier.png) – sichtbar tatsächlich freigelegte tiefere
Schicht, reales Werkzeug und Abtragsmarke.
[Kristalleis](crystal.png) – tatsächlich freigelegter blass-türkiser
Boden am echten tiefen Schnitt, Scanner Kristalleis mit 5 % Wirkung,
Sturmfeuerzeug im Bild. Die feine treppenartige Schnittkante und
Detaillierung der sichtbaren Eiswände betreffen die separate E99/E105
Abnahme. Die PNGs zeigen jeweils den Endzustand **nach** Loslassen,
nicht lebende Partikel; dafür sind die aktive Bildaufnahme und der
echte Motor/Scanner/Partner- sowie Rejoin-Mix als nächste Prüfung nötig.

Diese Teilabnahme schließt E110 nicht automatisch. Realer Paar-Mix
einschließlich Wiederbeitritt, Wald im laufenden Spiel und tatsächliches
Gegenhören bleiben gesonderte Qualifikationsnachweise.

