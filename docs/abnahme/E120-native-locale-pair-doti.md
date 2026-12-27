# E120/E191 – gemeinsame echte lokale Sprach-/Kaufabnahme

Basis `1c8cd139`, ergänzendes isoliertes Review-Opt-in; keine Spielmechanik, Lokalisierungs-/Produktdaten, Kaufautorität oder Replikationsregeln geändert. Der vorhandene E120-CPU-Test `shop::purchase_identity_tests::e120_distinct_client_locales_share_one_authoritative_purchase` bleibt der tatsächliche deterministische Kauf-/DE/EN-Replica-Nachweis. Dieser Zusatz liefert den bislang fehlenden nativen Bild-/Interaktionspfad, **nicht schon dessen Ergebnis**.

## Ein gemeinsamer GPU-Lauf statt weiterer Prozesse

Im exakt eingefrorenen Release/Asset-Stand mit bereits vorgesehenem E191-Netz-/E161-Consent-Lauf kombinieren:

```powershell
pwsh -NoProfile -File tools/review_e191_pair.ps1 -Executable <absolute frozen eisplanet.exe> -ExpectedSha <64 hex> -ExpectedAssetsSha <64 hex> -ExpectedCommit <40 hex> -ReviewRoot <fresh local e191-pair-...> -ConsentCancel -LocalePurchase
```

Ohne `-LocalePurchase` exakt der bestehende Nachweis mit sieben PNGs, ursprünglichen Zeitlimits und Quittung. Mit Opt-in: gleiche zwei lokalen echten Spielprozesse und im Consent-Modus vier TCP-Verbindungen; kein zusätzlicher Verbindungs-/Gameplay-Reset. Maximal 340 s Gesamtzeit / 150 s Einzelschritt, gewöhnlich nur ein First-Minute-Einkommenslauf zusätzlich. Die ursprüngliche E161-Escape/Stale-Token-/Accept-Abnahme und die beiden tatsächlichen E191-Rejoin-/Cancel-/Apply-/Retry-Routen werden vollständig abgeschlossen, bevor die Erweiterung beginnen kann. Der Host muss dabei den ursprünglich unveränderten Rundenzustand nach beiden Rejoins belegen; diese Aussage wird in der erweiterten Quittung ausdrücklich auf die Rejoin-Phase begrenzt.

Danach verwendet der tatsächliche Gast die bereits für E105 erprobte native Eingaberoute in der bestehenden Startwelt (`review_ui.rs`): tatsächlicher Rampen-Ausgang und Bodenkarte, echte Fokussierung/Spiel-Cursorerfassung, native W/A/S/D-/Mausnachrichten, beobachtete reguläre Einnahmen sowie native Tastatur B/Enter. Kein direkter ECS-Kaufaufruf, kein Outbox-/Action-Insert, keine Geld-/Pose-/Eis-/Receipt-Manipulation, kein kostenloser Sandbox-Kauf. Die reale Starterausrüstung, die vorher unveränderte Ledger, wirklich abgetragenes Eis, positiver tatsächlicher Preis und regulär verdientes Teamgeld sind harte Vorbedingungen. Nur dieselbe vorhandene Katalog-Observer-Kette erzeugt die Gastaktion. Der Host führt keinen Kauf aus.

Beide Prozesse warten auf tatsächlichen, konsistenten `PurchaseFeedback` für **PlayerId::GUEST**, `Buy(Werkzeug, feuerstock)`, `seq > 0`, `reason = None`, zwei gemeinsame freigeschaltete Hilfsmittel, tatsächliche Gast-Auswahl und beendete Eingabe. Überprüft wird die exakte Rechnung `initialer Wallet + earned − canonical price = wallet` (Toleranz 1e-8), keine weiteren Abschlüsse; keinerlei kostenlose Sonderpfade. Der vorhandene E105-Receipt-Fingerprint wird aus jeweils **lokal beobachteten** echten Ressourcen unabhängig gebildet: Seed, letzter Volumen-Accounting-Seq, Kauf-Seq, Wallet-/Einnahmen-/Abtrags-/Preisbits. Erst gleicher Fingerprint beider Prozesse + beide erfolgreiche Bildnachweise + weiterhin unveränderte lokale Einstellungen erlauben den gemeinsamen Abschluss. Ersetzte lokale Sprachwerte, abgelaufene/fehlende/abgelehnte Quittung, falscher Kauf, ungleicher Fingerprint, unbeabsichtigter Linkverlust oder fehlende PNGs scheitern geschlossen. Finales bewusstes Host-Ende nach bereits bestätigter Gleichheit ist kein neuer Rejoin. Der Gast muss seine nach zwei Rejoins persistierten EN-Einstellungen behalten; Host DE/Originaldatei unverändert. Kein reales Save, kein privater Invite/Endpoint in PNGs/Quittung/Summary. Einmaliger Fokus nur auf den eigenen geprüften Gastprozess; keine fremden Fenster/Prozesse, keine gefälschte Fokusmeldung.

Weitere tatsächliche 1280×720-PNGs (zusätzlich zu bisherigen sieben):

- `host-locale-before.png`, `guest-locale-before.png`: jeweils echtes lokales Katalog-Heading, Teamkonto und vollständiger längerer gemeinsamer Bedienhinweis in DE/EN.
- `host-locale-after.png`: lokalisierter Besitzstatus desselben erworbenen Gegenstands und eigener sichtbarer `Ausrüsten`-Button.
- `guest-locale-after.png`: lokalisiertes `Flint and steel`, `Equipped` und echte `Confirmed: Flint and steel`-Kaufquittung.

Die unveränderte E191-Glyphgrenzen-/CalculatedClip-/UI-Kamera-/Native-Pixelprüfung gilt für alle Texte; keine nachgerenderte Mockup- oder Textausgabe, echte PNG-Hashes im sanitisierten Summary. Der englische Empfänger zeigt die echte Rückmeldung seines eigenen Kaufs, der deutsche Host die real geteilte Freischaltung (kein erfundener Host-Toast). Das Sprach-Setting einschließlich Platteninhalt wird nach beiden Rejoins erneut geprüft; kein Rückschluss auf echte physische zwei PCs oder externe Tunnel.

## Verifizierter Status dieser Änderung

Rust-Syntax via `rustfmt --edition 2024 --config skip_children=true --emit stdout`, PowerShell-Parser und `git diff --check` wurden lokal ohne GPU/Fremdprozess erfolgreich ausgeführt. Kein neuer paralleler Cargo-/GPU-Lauf: zentrale Compile-/CPU- und echte kombinierte Native-Ausführung durch Koordinator noch offen. Keine visuelle Abnahme, kein tatsächlich produzierter Kauf und keine Laufzeitmessung dieses Opt-ins vorgetäuscht. Falls das lange Label oder Fokus im echten Run nicht besteht, UI/Route konkret nacharbeiten und nicht den strikten Pixel-/Glyph-Gate herabsetzen.
