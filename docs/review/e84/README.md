# E84 – Bevy-Spielprobe vor und nach visueller Nacharbeit

**Stand offen.** Frozen Iteration 2, 26.12.2026, RTX 2070 SUPER / Vulkan,
1600×900. Beide isolierten Läufe beendeten sich erfolgreich mit 35 bzw.
38 tatsächlichen GPU-Bildern. Die Ego-Probe verwendet normalen nativen
Space-/W-Tastendruck, die Partnerprobe synthetische Gästeaktionen über die
Host-Inbox (kein externer Rechner). Der Kauf erfolgte im normalen
autoritativen Shop-Pfad. Keine fremden Spielstände verwendet.

[Reale Bildfolge vor Verfeinerung](flight-before-refine.jpg): Start und
tatsächlicher Schub, danach schublose Gleitphase und Landung. Der
Rückenträger sitzt am bestehenden Winteranzug; die eigene Ansicht bleibt
ohne Rücken-/Düsenmodell. Die eigenen gepolsterten Hände reagieren
sichtbar auf Schub und die HUD-Anzeige zeigt den Verbrauch. Beim
synthetischen Gast bleibt der Rückenaufbau auch in der Gleitphase sichtbar,
aber die beiden Leuchten verschwinden sofort bei bestätigtem Schubende.
Die gelandete Figur hat keine alte Leuchte.

| Beobachtete Werte | Ego | synthetischer Partner |
|---|---:|---:|
| Anfangsreserve | 5,000 s | 5,000 s |
| Tiefste Reserve | 4,133 s | 4,333 s |
| Maximale Höhe | 7,733 m | 6,333 m |
| Schub am Ende | 0 | 0 |
| Reserve in letzter Bodenprobe | 4,353 s | 4,572 s |

Beide: bestätigte Zündung, sichtbare/abgerechnete Leistung, Ausschalten
in der Luft, Landung, Regeneration am Boden. Die bestehende integrierte
automatisierte Suite meldete die E83- und E84-Tests erfolgreich,
einschließlich der Audio-Request-Lebenszyklen. Kein fehlender SFX-Clip
im Spielprotokoll. Ton wurde nicht synchron aufgenommen oder als gehört
behauptet: Klangqualität aus der echten Mischung und Abbruch im realen
Sitz-/Verbindungswechsel bleiben daher offen.

Kritisches subjektives Urteil: In der ursprünglichen Bildfolge wirken
überlagerte blaue Kugeln wie einzelne Tropfen, der Reif wie weiße Punkte.
Daraufhin Commit adb1a85: zwei zusammenhängende, farb-/alpha-auslaufende
dekorative Schubmeshes pro Leuchtkörper statt drei Kugeln; weich
auslaufende radiale Reifkarten und vier gemeinsame Alpha-Abstufungen.
Dies ändert ausschließlich Darstellung. **Erneute GPU-Sichtprobe
erforderlich**, nicht als bestanden behauptet. Zweiter Rechner, reduzierter
Kamerabewegungsmodus und gleichzeitiger Ton im tatsächlichen Spiel
bleiben offen.
