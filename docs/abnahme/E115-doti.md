# E115 – isolierte Entwicklerkonsole

Produktiver Anschluss nur, wenn **Debug-Build UND Cargo-Feature dev** gesetzt sind; reguläre Release-Builds enthalten keinen Konsolencode. Zusätzlich gilt `EISPLANET_DEV_CONSOLE=1` ausschließlich in einer tatsächlich von E234 gestarteten und exklusiv beanspruchten **Sandbox**. Review, Demo, normale Welten, Gast, Host, fehlender Kontext und ausstehende/aktive Netzwerkverbindungen scheitern geschlossen. Es entsteht keine neue ActionKind- oder Netzwerk-Nachricht für die Konsole. Die vorhandene E234-Speicherkennung schützt normale Saves. Kein Cheat-Befehl für produktive Achievements.

## Start

Ein frisches, isoliertes Profil nach E234 anlegen, keine bestehende Welt verwenden. Beispiel Windows PowerShell, im Projektordner; dieses Environment nur in der Entwickler-Shell setzen:

```powershell
$run = Join-Path $env:TEMP ('e115-dev-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $run | Out-Null
$profile = Join-Path $run 'profile'
New-Item -ItemType Directory -Path $profile | Out-Null
$marker = "EISPLANET_TEST_WORLD_V1`nkind=sandbox`nid=$([guid]::NewGuid().ToString('N'))`n"
Set-Content -Encoding utf8NoBOM -LiteralPath (Join-Path $run '.eisplanet-test-world') -Value $marker -NoNewline
$env:EISPLANET_TEST_WORLD = $run
$env:LOCALAPPDATA = $profile
$env:APPDATA = $profile
$env:EISPLANET_DEV_CONSOLE = '1'
$env:EISPLANET_DEV_SCENARIO = 'scenario start 42'
cargo run --locked --offline --features dev
```

Der Fenstertitel kennzeichnet wie bisher die Sandbox. F11 öffnet/schließt die lokale Konsole im Spiel. Enter sendet genau einen begrenzten Eingabesatz. Solange die Konsole offen ist, gehen Lauf-/Werkzeug-Eingaben nicht ins Spiel; die vorbereitete Testwelt darf weiter simulieren. Der optionale Startbefehl wird einmal über dieselbe Whitelist verarbeitet; alternativ eine lokale Runde starten und F11 verwenden. Befehle (ASCII):

- `seed 42` / `scenario start 42`: normale neue autoritative **Volumenrunde**, aktuelles Profil, angegebener seed.
- `scenario fleet 42`: neue Volumenrunde mit E234-Sandboxstartkapital im explizit eingefrorenen Balancing; G-Klasse, Unimog, Cessna über unveränderte gewöhnliche Kaufaktionen mit Rechnung, geprüften Aufstellorten und eindeutigen IDs. Fehlende Quittung/Platzierung bricht ab, nicht behaupten, dass Fahrzeuge existieren. Keine künstliche Veränderung von Ledger.earned oder bereits laufender Welt.
- `scenario near-free 77`: absichtlich kleine **echte** 12-m-Volumen-Testwelt, zwölf geodätische Felder, tatsächliche E97-Tickangebote über elf Felder; echte Volumenbilanz, Zahlungen, Gasfreilegung und Abschlusslogik. Ein Restfeld bleibt bewusst übrig. Kein teurer Gesamtplanetenvollabtrag, kein Setzen künstlicher Prozentwerte.
- `status`: tatsächlicher Seed, realer Feldfortschritt, Anzahl Fahrzeuge und Geld aus den bestehenden Ressourcen.
- `teleport 4`: Ziel ist die gültige Feld-ID und der echte Terrain-Support. Keine frei schwebende Spielerposition, kein Teleport aus sitzendem Fahrzeug, kein HomeBase-/Blockierungs- oder Unterwasserziel. Löscht veraltete Lauf- und Schubwünsche und vernäht das lokale Kamerasample.
- `save test42`: schreibt nur einen neuen `e115-test42.eis` ins markierte lokale Testroot über die produktive Save-API; kein Überschreiben und keine frei wählbare Pfadangabe. E234 validiert die reale Dateikennung. Save während Setup nicht möglich.
- `weather`: verweigert sich ausdrücklich bis echte E127-Wetterautorität verfügbar ist. E176-Studio-Wetterdarstellung ist **keine** alternative Weltwettersimulation. Spätere Gameplay-Systeme ergänzen ihren validierten Befehl in der zentralen Whitelist, unter demselben Gate.

Die normale E234-Sandbox erlaubt weiterhin nach explizitem Rollenwechsel isolierten Loopback-Koop; die Konsole verweigert in diesen Rollen **alle** Befehle. Es wird nicht behauptet, den bestehenden Netztransport selbst umzubauen. Kein Entwicklerparameter gelangt als eigener Gast-Befehl in den Transport.

## Prüfung und verbleibende Gates

```powershell
cargo test --locked --offline --bin eisplanet e115_ -- --nocapture --test-threads=1
```

Tests: strikte Whitelist/Integergrenzen/Dateiname, rollen- und modusabhängige Sperren, echter kompakter Volumen- und Wallet-Nachweis über den E97-Produktionspfad. Weitere notwendige Nachweise: native F11-Interaktion im expliziten isolierten **dev**-Build, tatsächlich bestätigte Flottenkäufe, Sandbox-Save/Load und Kontrolle der unveränderten offiziellen Datei. E127 bleibt offenes Integrationsgate für veränderbares Wetter. Keine visuelle Abnahme aus dem CPU-Test ableiten.

## Zentraler CPU-Nachweis (integrierter Stand)

Log `campaign-combined-cpu-r3-20261227.log`: alle drei E115-Tests bestanden. Seed 77, 12-m-Kleinkugel: 11/12 vollständig abgetragene Felder, tatsächlicher Mittelwert des Feldfortschritts 94,596 %, 11.423,680850 m³ entfernter echter E97-Bestand, 419.472,151125 direkt über die autoritative Wirtschaftsberechnung gebuchter Gesamtverdienst. Der Test prüft E101-Konto und Quittungen; dies ist kein realer Werkzeugtempo-/Spielzeitvergleich. Integrierter CPU-Gesamtstand 622 bestanden, 0 fehlgeschlagen, 13 ignoriert. Keine native F11-/Flotten-/Datei-Abnahme vorgetäuscht.
