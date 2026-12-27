# E228 · unveränderliche V4-Formatfixture (Teilnachweis)

**Status: Generator/Regression vorbereitet, E228 bleibt offen (E112 und echte Koop-Lastabnahme).** Zuteilung Slot6, Main `82ccd9f`. Keine produktiven Format-, Protokoll-, Save- oder Profiländerungen. Keine GPU, keine Performance-/Native-Abnahme durch dieses Paket.

## Inhalt und Provenienzgrenze

Test-only `src/save.rs::tests::golden_v4` benutzt die echte dauerhafte V4-Registry in der produktiven Anmeldereihenfolge. Seed 77, Radius 100 m, 25 m² Zielfeldfläche; normale eingefrorene übrige Spielwerte. Echte IcePlugin/E97-/E101-Batches mit beschleunigtem synthetischem Wärmeangebot erzeugen reale abgeschlossene sowie partielle Felder, erhalten sub-mm Restwärme und echte Boni. Das ist **keine Progressions- oder Spielratenmessung**. Echte Shop-/Fleet-/RobotsPlugin-Actions kaufen Feuerstock, Scannerstufe 2, G-Klasse, Tempo-Upgrade und einen kleinen Roboter aus den tatsächlich erwirtschafteten Mitteln; Host sitzt im Fahrzeug, Gast ist verbunden und hat einen aktiven alten Werkzeugwunsch, Fahrzeug-Dauerinput gesetzt. Gasfelder stammen aus tatsächlicher Generator-/GasPlugin-Logik. Historische Quittungen/Markierungen sind absichtlich nichtleer, aber transient. Kein künstlich gefülltes Teamkonto, kein persönlicher Speicherstand.

Der ausschließlich mit `#[cfg(test)]` kompilierte Exporter nutzt den bestehenden `CapturedRound`/kanonischen V4-Payload und die bereits vorhandene normale Test-Envelope-Encoderfunktion. Kein Umetikettieren einer `EISTEST1`-Datei. Er validiert die tatsächlichen normalen `EISPLAN1`-Bytes vor dem Schreiben durch den bestehenden Decoder und `prepare`. Die Produktions-API (`save`, `load`, `default_path`, Kontextprüfung) bleibt unverändert. Die erzeugte synthetische Normalformatdatei befindet sich bis zur geprüften Übernahme in einem isolierten Testordner und kann dort nicht mit regulärem Spiele-Load geöffnet werden. Beide Artefakte werden ausschließlich per `create_new` unter dem explizit markierten Review-Root geschrieben und synchronisiert. Kein eigentliches Spiel wird gestartet, kein Standardprofil geöffnet.

## Zentraler erstmaliger Export (genau ein Test, frisches Verzeichnis)

Im integrierten Worktree zuerst `cargo test --locked --offline --no-run` mit zentralem Buildslot. Die nachstehende PowerShell-Skizze nur für einen neuen dedizierten lokalen Review-Root (kein persönlicher Pfad, keine Wiederverwendung einer bestehenden Testwelt). Kein `-Force` beim Anlegen und keine Umgebungsvariablen dauerhaft ändern. Den Testprozess separat mit **explizitem** isoliertem Datenprofil aufrufen, nicht das normale Spiel.

```powershell
$run = Join-Path $env:TEMP ('e228-golden-v4-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $run | Out-Null
$profile = Join-Path $run 'profile'
New-Item -ItemType Directory -Path $profile | Out-Null
$marker = "EISPLANET_TEST_WORLD_V1`nkind=review`nid=$([guid]::NewGuid().ToString('N'))`n"
Set-Content -Encoding utf8NoBOM -LiteralPath (Join-Path $run '.eisplanet-test-world') -Value $marker -NoNewline
# Nur in separatem Testprozess/temporärem PowerShell-Environment:
$env:EISPLANET_TEST_WORLD = $run
$env:EISPLANET_REVIEW_E228_GOLDEN_EXPORT = '1'
$env:LOCALAPPDATA = $profile
$env:APPDATA = $profile
$env:XDG_DATA_HOME = $profile
cargo test --locked --offline e228_export_golden_v4_once -- --ignored --nocapture --test-threads=1
```

Alternativ den aus zentralem `--no-run` entstandenen unveränderten Test-EXE direkt mit `e228_export_golden_v4_once --ignored --nocapture --test-threads=1` im isolierten Environment starten; erforderlich ist **genau** dieser Test. Bei Fehlschlag nicht kopieren und keinen vorhandenen Output überschreiben; neuen markierten Root verwenden. Das E234-Bootstrap prüft Marker, lokale/kanonische Pfade, frisches Datenprofil/Lease und Schutz persönlicher Daten. E228 prüft zusätzlich ausschließlich Marker und `profile` im Root sowie ausschließlich Lease/Claim im Profil. Dateinamen fix, keine beliebige Exportzielvariable. Neu erzeugte Dateien `golden-v4.eis` und `golden-v4-proof.toml` mit actual `E228_GOLDEN_V4_EXPORT`-Log vergleichen, SHA-256 und Größe ermitteln, anschließend einmalig in `tests/fixtures/e228/` übernehmen (Dateien dürfen dort noch nicht existieren). Keine Marker/Profile/andere Testdaten übernehmen. Exakten integrierten Source-Commit und Hash in Fixture-README festhalten. Der Testprozess darf kein normales Benutzerprofil benutzen oder dauerhafte Umgebungsänderungen hinterlassen.

## Normaler Regressionstest (nach tatsächlicher Übernahme)

`cargo test --locked --offline e228_golden_v4_frozen_fixture_loads_without_rebooking -- --nocapture`

Der echte normale canonical Load öffnet ausschließlich den fest benannten Repository-Fixturepfad. Vergleicht tatsächlichen Binärfingerprint, Payload- und State-Fingerprints, eingefrorenes Profil, Terrain-/Restwärme-/Accounting-Daten, Tick, Geld/Bonus, genaue gekaufte Upgrades/Roboter und den Sitzvertrag; lokale TOML-Weltgröße ist bewusst abweichend. Installiert in eine neue Solo-Welt, prüft alle unveränderten langlebigen Ressourcendaten, setzt Verbindung und alte Steuerwünsche korrekt zurück und startet einen gewöhnlichen leeren Tick ohne Wiederbuchung historischer Mengen/Boni. Save wird stets nur gelesen, niemals regeneriert oder überschrieben. Fehlt Datei bzw. Proof, schlägt der normale Test ausdrücklich fehl (der separate ignorierte Exporttest lässt sich vor der ersten Übernahme trotzdem bauen).

**Tatsächliche Export-/Hash-/Lade-Ergebnisse:** noch nicht ausgeführt; zentraler Koordinator ergänzt die realen Werte und Revision nach erfolgreichem Lauf. Neuer Save-Stand für E114/E161 weiterhin mit dieser unveränderten historischen V4-Datei testen. E228 bleibt bis zu seinen übrigen Pflichtnachweisen offen.

### Zentraler tatsächlicher Export und Lade-Nachweis
f517633 (Normalformat EISPLAN1), exact 70.877 bytes SHA256
D7B110A9EDF11BC0400CE3AD93792FC304AC9B1C4402FD8565D7688396C5ABE0.
Proof 933 bytes SHA256 CA9FF807CFA66F6236030521FD399F8E154D46AA269CE65E7FEFAFCE2B84001D.
Expliziter einmaliger Export 1/1 und normaler frozen load 1/1 tatsächlich
bestanden; keine Neuauszahlung, 40 Felder/9 komplett/11 Residualregionen,
realer Kontostand 233.142543809. [Unveränderliche Fixture](../../tests/fixtures/e228/README.md).
