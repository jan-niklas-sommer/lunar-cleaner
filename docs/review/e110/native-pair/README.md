# E110 – Tatsächliche Koop-Mischung und Wiederbeitritt

## Messaufbau und Gültigkeit

Native Spiele **50b13d4**, SHA256
`F9AF78C2F5B63E63E3881FFB5EEFE8C8052FC34029133D381A85E4BA4A36C9F4`,
Bevy 0.20.1, RTX2070 SUPER, 1280×720. Drei getrennte frische
Volumenrunden, reale Host-/Gast-Verbindungen per Loopback, nach jeder
Arbeitsphase Gast normal getrennt und eigener frischer Gast wieder
beigetreten. Kein zweiter Rechner/WAN nachgewiesen. Neun tatsächlich
abgeschlossene Spielprozesse mit Exit 0, je originalem Prozess-WAV, PNG,
keine native Fehler-/Panic-Meldung. Die korrigierte exklusive PID-/
Startzeitprüfung und ausschließlich auf den eigenen Spielprozess
begrenzte WASAPI-Aufnahme schützen andere Spiele und Apps. Kein
Mikrofon und keine Änderung der Systemlautstärke/Mute.

Fixture setzt nur Testpersonen an natürlich generierte Schichten, legt
sie durch **wirklich gebuchten** beschleunigten Abtrag frei und finanziert
so Scanner 2 und Fahrzeug. Die hohen Anfangs-Abträge auf Screenshots
sind Vorbereitung, nicht Leistung im Messfenster. Danach folgen echte
Shop-, Einsteig-, Fahr- und Werkzeugaktionen über die normalen
Host-/Gast-Auftragswege. Host Scanner 2 liest das jeweilige Material
real aus, Gast fährt eine G-Klasse; kein künstlicher Materialton,
Motorloop, Partikel-Abtragsbon oder Scanner-Ton. Der Scanner ist visuell,
kein eigens erfundener Klang. Schnee/Atem; Gletschereis bzw.
Kristalleis/Sturmfeuerzeug, je etwa 4,2 Sekunden echte Werkzeugphase.
Die Bevy-Sinks werden mit positivem Gain und tatsächlichem
Fortschreiten der Position beobachtet. Das Prozess-WAV zeichnet den
ungefiltert laufenden nativen Mix auf, nicht die Quelldateien.

| Material / Seed | Host-Abtrag/Spielgeld | Kontakte Host/Gast; beobachtete Bruchstarts je Seite | Reale Fahrzeug+Material-Sink-Überlappung Host/Gast | Rejoin-Bon |
|---|---:|---:|---:|---:|
| Schnee / 3038299484234340494 | 0,000984973 m³ / 0,049248626 | 5 / 5; 5 / 5 | 127 / 130 Bilder | 6 |
| Gletscher / 9189790222939224875 | 0,022451874 m³ / 0,673556205 | 126 / 89; 1 / 1 | 293 / 297 Bilder | 128 |
| Kristall / 13084167400828202280 | 0,000310625 m³ / 0,068337488 | 13 / 13; 1 / 1 | 215 / 211 Bilder | 14 |

Die niedrigere Zahl der Gast-Bons beim dauernden Gletschertick folgt
den zusammengefassten autoritativen Delta-Ständen und ist kein Verlust
von Masse/Geld: der frische Gast erhält den endgültigen identischen
Snapshot. Kein doppelter Bon im Gast/Host, bei 126 Gletscherkontakten
bewusst nur je **ein** beobachteter Bruchstart. Schnee-Atem erzeugt
einzelne zeitlich getrennte Impulse, nicht Dauerknacken. Gast fährt
real ~2,6 m/s, lässt los; beide Materialstimmen enden. Der Host sieht
den Gast tatsächlich getrennt, bestätigt vor Rejoin keine alte
Material-/Motorstimme, danach dieselbe Receipt-Sequenz und zweiten
Disconnect. Frischer Gast bestätigt Scanner 2 und stabilen Snapshot,
keine alte Material-/Motorstimme und keine historische Receipt als neu.
Alle drei Rejoin-Prozess-WAVs enthalten lediglich sehr leise tatsächlich
aufgezeichnete UI/Umgebungsanteile, nicht behauptete digitale Stille.

[Originale gefilterte Ereignis-/Sink-/PCM-Daten, Hashes](pair-proof.txt)
und technische Harness-Ergebnisse für [Kristall](crystal-results.json)
und [Schnee/Gletscher](snow-glacier-results.json). Vollständige rohe
WAVs und PNGs sind in den lokalen frischen Review-Ausgabeordnern
`e110-native-50b13d4-pair-crystal` bzw.
`e110-native-50b13d4-pair-snow-glacier` (neun PCM-SHA256 im Protokoll).

## Tatsächlich aufgenommener Mix, blind vergleichbar

44,1 kHz stereo PCM16, alle gemessenen Arbeitsfenster vollständig;
keine WASAPI-Discontinuities, kein Clipping. UTC-zu-PCM-Zuordnung
näherungsweise, nicht subframegenau. Keine Klangnormalisierung in den
sechs kurzen, **unverändert aus dem Original geschnittenen** Ausschnitten:

| Material | Host 1,6 s / RMS + Peak im gesamten Arbeitsfenster | Gast 1,6 s / RMS + Peak im gesamten Arbeitsfenster |
|---|---|---|
| Schnee | [Host](snow-host-native-1.6s.wav) −44,18 / −28,99 dBFS | [Gast](snow-guest-native-1.6s.wav) −44,75 / −32,03 dBFS |
| Gletscher | [Host](glacier-host-native-1.6s.wav) −37,63 / −24,47 dBFS | [Gast](glacier-guest-native-1.6s.wav) −42,77 / −29,19 dBFS |
| Kristall | [Host](crystal-host-native-1.6s.wav) −36,57 / −23,65 dBFS | [Gast](crystal-guest-native-1.6s.wav) −43,03 / −30,48 dBFS |

- [Blinder Vergleich: echter Host-Mix, drei × 4 s](blind-native-host-4s-each.wav), [Schlüssel](blind-native-host-4s-each.order.txt).
- [Blinder Vergleich: echter Gast-Mix, drei × 4 s](blind-native-guest-4s-each.wav), [Schlüssel](blind-native-guest-4s-each.order.txt).

Je Datei identischer −23 dBFS RMS-Zielpegel, nur gleichmäßiger Gain pro
Abschnitt, kurze Randfades und 0,35s Trenner; keine Frequenzbearbeitung,
kein ersetzter Motor oder synthetischer Nachbau. Objektiv differiert
Schnee deutlich vom dauernden Brennermix (Host-Spektralschwerpunkte
405/1633/1637 Hz; Leistung oberhalb 2,5kHz 2,1/24,9/25,3 %).
Gletscher und Kristall liegen als Gesamtsignal mit **demselben**
Brenner und realem Motor enger zusammen. Der reine Bruchanteil im
[früheren Solo-Nachweis](../native-solo/README.md) hatte stärker
differenzierte objektive kurze Anfangsfenster. Beim Gast dominiert
seine eigene Motorposition den Mix (90/878/603 Hz), was kein
robustes Materialklassifikationsverfahren ist. Die Blinddateien
ermöglichen eine wirkliche Hörprüfung, aber der Multimedia-Playback-
Versuch zeigte fehlende Audioinput-Unterstützung; **kein subjektives
Hörurteil und keine vorgetäuschte hörbare Unterscheidbarkeit**.

## Native Sichtprüfung – Befund ausdrücklich nicht verschwiegen

| Material | Host aktive Phase mit Scanner | Gast aktiv (Fehlerbild) | Gast Endzustand | Frischer Wiederbeitritt |
|---|---|---|---|---|
| Schnee | [Bild](snow-host-view-active.png) | [Bild](snow-guest-view-active.png) | [Bild](snow-guest-view.png) | [Bild](snow-rejoin-view.png) |
| Gletscher | [Bild](glacier-host-view-active.png) | [Bild](glacier-guest-view-active.png) | [Bild](glacier-guest-view.png) | [Bild](glacier-rejoin-view.png) |
| Kristall | [Bild](crystal-host-view-active.png) | [Bild](crystal-guest-view-active.png) | [Bild](crystal-guest-view.png) | [Bild](crystal-rejoin-view.png) |

Alle Bilder wurden tatsächlich betrachtet. Der Host liest die
angezielte Schicht korrekt, Kristall blass-türkis, Gletscher auf der
Nachtseite dunkel, Schnee hell. Aktive Standbilder allein belegen
nicht zuverlässig eine visuell differenzierte Partikelsequenz.
**In allen drei vorzeitigen aktiven Gastaufnahmen nach dem großen
Fixture-Ortswechsel fehlen sichtbare Boden-/Fahrzeugflächen**;
Sternenfeld, teils entfernte Blockout-/Rasterfragmente, trotz echter
Fahrtelemetrie und passender Scanner-/Feldabfrage. Endzustände und
Wiederbeitritt zeigen wieder Oberfläche und Fahrzeug. Der Befund
wurde an die Render-/Netz-Integration weitergegeben. Nicht als
visuelle Abnahme ausgeben; die technische Audio- und Snapshot-Prüfung
bestand unabhängig davon. Die Bilder bleiben als echte Regression-
Belege erhalten. Eine spätere auf Renderbereitschaft wartende
Aufnahme muss den Befund beheben oder ursächlich erklären, nicht
nur verdecken.

E110 kann daraus technisch die drei gemeinsam mit Motor/Scanner/
Partner erfassten Materialien, begrenzte Ereignisauslösung und
Wiederbeitritt nachweisen. Wald im laufenden Spiel (ausschließlich
wirklich freigegebene Baumgruppen) bleibt gesondert nachzuweisen;
E105-Abhängigkeit, visuelle Partikelprüfung und tatsächliches
Gegenhören bleiben klar getrennte Qualitätsgrenzen.
