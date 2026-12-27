# E232 – Kernteam, produktiver Preisvergleich (Teilnachweis)

**Code `eb7cc91`, Basis `b9c60d4`.** Keine Änderung von TOML, Preisen, Wirtschaftstarifen, Eis- oder Kaufheuristik. Simulator-Teil [separat abgenommen](../../tools/simulation/E232-acceptance.md); profilgenaue Feldgrenzen werden getrennt vom zuständigen Kernagenten nachgewiesen. Keine vollständige E232-Abnahme allein aus dieser Änderung.

## Befund und Korrektur

Der Shop hatte einen anderen numerischen Deckungsgrenzwert als der Host (`price.abs()*1e-9` statt `(price*1e-12).max(1e-9)`). Deshalb war ein echtes Raumschiff zum Standardpreis 150.000 bei einem Kontostand 149.999,99995 lokal anklickbar, obwohl der Host denselben Kauf ablehnte. Bei sehr kleinen Preisen konnte der Shop umgekehrt einen tatsächlich zulässigen Host-Kauf blockieren.

`Ledger::affordability(price)` ist nun die gemeinsame produktive Bezahlbarkeitsprüfung. Für gültige endliche, nichtnegative Werte bleiben der bestehende Host-Vergleich samt Rundungstoleranz und tatsächliche Belastung `(money-price).max(0)` unverändert. Ungültige Preise bleiben vor doppelten Aufträgen abgelehnt; bei gültigen Preisen behält die Duplikatprüfung Vorrang vor fehlenden Mitteln. Ungültige nichtfinite/negative Konten werden bewusst nicht als Zahlungsmittel behandelt. Nur die autoritative Fachbuchung verändert Konto und Bestand, nie der Vergleich oder das Angebot.

Alle Kauf-/Versorgungs-/Upgrade-Zeilen aus `Stock::rows` verwenden dieselbe Host-Grenze. Auch die Quote stellt eine numerische Unterschreitung innerhalb der erlaubten Rundungstoleranz als gedeckt dar, nicht als zweite UI-eigene Zahlungsverpflichtung. Tatsächlich fehlende Minibeträge unter 0,0001 erscheinen als `< 0,0001` statt optisch gerundetem Nullbetrag. Im Volumenmodus bleibt die ungeeignete m²-Ersatzschätzung unterdrückt. Eine Pipeline bleibt ein Preis pro Meter, über die endgültige Länge/Deckung entscheidet wie bisher die tatsächliche Platzierung. Im Koop ist nur die jeweils empfangene autoritative Konto-Replik Grundlage der lokalen Anzeige; Änderung zwischen Anzeige und Hostprüfung kann weiterhin eine berechtigte serverseitige Ablehnung auslösen, niemals einen zusätzlichen Debit.

## Reproduzierbare Regressionen

`shop::catalog_ui_tests::e232_real_stock_quote_and_host_purchase_use_same_exact_boundaries`: reale unveränderte Standardpreise, echte `Stock::rows` / `Stock::quote` statt nachgebauter UI-Formel, echte E29-Tool- und E20-Fleet-Kaufsysteme (`FixedUpdate`) in einem Headless-Bevy-World. Synthetische Wallet-Werte ausschließlich in der Testfixture, kein Nutzersave, kein beschleunigter Volumenfortschritt oder Nachbau der Kaufbuchung. Prüfmatrix:

| Katalogartikel / Preis | Kontostand (Differenz zum Preis) | Soll UI/Host |
|---|---:|---|
| Feuerstock 0,30 | −0,000000002 | blockiert / abgelehnt |
| Feuerstock 0,30 | −0,0000000005 | gedeckt / gekauft (bestehende Toleranz) |
| Feuerstock 0,30 | exakt | gedeckt / gekauft |
| Feuerstock 0,30 | +0,000000002 | gedeckt / gekauft |
| Raumschiff 150.000 | 149.999,99995 absolut | blockiert / abgelehnt |
| Raumschiff 150.000 | −0,0000003 | blockiert / abgelehnt |
| Raumschiff 150.000 | −0,000000075 | gedeckt / gekauft (bestehende Toleranz) |
| Raumschiff 150.000 | exakt | gedeckt / gekauft |
| Raumschiff 150.000 | +0,0000003 | gedeckt / gekauft |

Pro Fall müssen reale UI-Blockierung und Angebotsdeckung, tatsächlicher Host-Receipt, freigeschalteter Bestand bzw. tatsächlich gekauftes Fahrzeug und exakte Kontobelastung übereinstimmen. Wiederholung desselben Auftrags: keine Mehrbuchung/zweites Fahrzeug. Ungültige Wallet-Werte können keine numerisch gedeckte Quote/akzeptierte Bezahlbarkeit erhalten. `economy::ledger::affordability_tests::comparison_never_books_invalid_or_unaffordable_orders_and_preserves_duplicate_priority` prüft zusätzlich unveränderte Beträge, ungültige Preise/Konten, nicht gebuchte abgelehnte Aufträge, später finanzierbaren einmaligen Kauf und Duplikat-/Fehlerpriorität.

Die Tests sind Bestandteil des integrierten CPU-Laufs; Ausführung/Ergebnisse ergänzt Integrator. Kein Cargo/GPU im Feature-Worktree. Kein Grafik-/Input-Abnahmeersatz und kein tatsächlicher E194-Volumen-Balance-Playtest. Die bereits neu erzeugten 2.976 E232-Simulator-Datensätze benutzen weiterhin das alte Flächenmodell; keine behauptete Umrechnung in Volumenpreise.
