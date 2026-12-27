# E105 - Spielprobe vom ersten Atemzug zur Waldlichtung

## Normale gemeinsame Progression, Seed 42

Der gezielte CPU-Test auf integriertem Stand `a9d55cd` (tatsaechlich gelaufen, 1 bestanden, 0 fehlgeschlagen) verwendet ein regulaeres neues Host-Profil R2000 mit 4.842 Feldern, echten TCP-Transport auf localhost, einen beitretenden Gast und dasselbe feste 30-Hz-Simulations-/Einkaufsprotokoll wie das Spiel. Der Gast startet mit 0,00 Spielgeld, ausschliesslich normale Steuerung/Tool-/Buy-Actions im Outbox-Pfad, keine Testfinanzierung, keine Pose-Injektion, kein synthetischer Waermeeintrag. Der Test ist headless und keine zweite native Kameraaufnahme des Erstkaufs.

| Messpunkt | Tatsaechlicher Wert |
| --- | ---: |
| Zu Fuss zum Eis | Tick 161, 20,8038 m |
| Erster bezahlter Atemimpuls | Tick 163, 0,009749993, 0,000195000 m3 |
| Kauf erstmals moeglich | Tick 1065 |
| Kauf bestaetigt | Tick 1071, 35,700 simulierte s |
| Abgerechnete Impulse | 31, 0,006044996 m3 |
| Einnahmen vor Kauf | 0,302249778 |
| Tatsaechlicher Preis / Restkonto | 0,300000000 / 0,002249778 |
| Gemeinsamer Receipt / Order | 31 / 2137 |

Bestaetigte Belege, Tiles, Profil und Konto auf beiden Seiten exakt gleich. 7,292 s Test-Wandzeit; keine Performance-Abnahme. [Regulaerer nativer Einzelspieler-Erstkauf](review/e105/first-purchase.png) und [Scanner-/Abrechnungsbild](review/e105/scanner-four-receipt.png) zeigen normale Bedienung ohne Entwickleranzeige, keine erfundene Duo-Erstkaufaufnahme.

## Getrennter nativer Teststand

[769cc64: tatsaechlicher Koop-Grove, Speichern und Wiederbeitritt](abnahme/E104-koop-769cc64.md), Seed 42, fuenf eigene Prozesse, acht sichtbare Nah-/Flugbilder beider Perspektiven vor/nach gespeichertem Rejoin und vier PCM-Aufnahmen. Reale Scannerstufe 4 aus erwirtschafteten 16.707,346781544, echter Abtrag 349,452554328 m3 und exakt gleiche sichtbare verwurzelte Fichte (E104). Rejoin-Luecke in der vorherigen Probe wurde behoben und zwei nicht freigegebene fruehe Ladebilder ehrlich verworfen. Der native Pfad zeigt Werkzeug-/Scanner-/Fortschrittswerte und Hoehen-/Bodenwirkung, keine Testgeld-Einzahlung. Der separat vorgezogene reale Ader-/Graben-/Flug-Probestand zeigte 668,605411 m3, Scanner 4, Resttiefe 5,412 m, Kristall-/Schwarzader und fuenf freigegebene Naturinstanzen; die fruehen groben Rechteckflaechen wurden mit E99 und der aktuellen Grove-Sichtabnahme korrigiert, keine Generalfreigabe fuer E109/E107.

Die reale gemeinsame Progression (Kernpfad im Test) und die getrennte native Zielszene ergaenzen sich. Beide Perspektiven des separaten Teststands sind mit tatsaechlichen, prozessgebundenen Tonaufnahmen dokumentiert. Kein subjektives Hoerurteil behauptet; der eigenstaendige E110-Blindvergleich und physischer Zwei-PC-/Tunneltest E112 bleiben offen. Persoenliches Playtest-Feedback ausstehend und kein Ticketblocker.
