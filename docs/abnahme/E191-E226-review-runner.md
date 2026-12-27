# E191 / E226: sichere native Review-Runner

**QA-Fix, kein neuer Spiel-/Rendernachweis.** Ausgangsstand `a53ccf9`. Nur `tools/review_e191_local.ps1`, `tools/review_e226.ps1` und dieser Beleg wurden geändert. Keine Produktiv-Guard-, Save-, Studio-, Asset- oder Manifeständerung. Keine Ticketabnahme aufgrund dieser Runner-Prüfung.

## Tatsächlicher Fehler und Reparatur

Der [E226/E235-Rim-A/B-Nachweis](../review/e226/326bfc4/README.md) (`d4e5b25`) dokumentiert zuvor einen echten, korrekten E234-Sicherheitsabbruch (Exit 2, kein Render) mit leerer, aber vorhandener `EISPLANET_REVIEW_SEQUENCE`. Auf PowerShell **7.7.0 / .NET 11.0.0** entfernte die frühere `.NET SetEnvironmentVariable(name, $null, 'Process')`-Verwendung den Eintrag nicht zuverlässig. Die dort ausschließlich im autorisierten Scratch-Runner erprobte `Remove-Item Env:name`-Korrektur ist jetzt in beiden regulären QA-Runnern umgesetzt.

- `Invoke-ReviewEnvironment` nimmt vor jedem einzelnen Child-Start einen Presence-/Value-Snapshot der berührten Prozessvariablen. Alle vorhandenen `EISPLANET_*`/`LUNEX_*`, explizit gesetzten Child-Werte und `BEVY_ASSET_ROOT`, `CARGO_MANIFEST_DIR`, `RUST_LOG` werden tatsächlich entfernt, bevor nur die für diesen Lauf ausgewählten Werte gesetzt werden. Kein `Start-Process -Environment` mit `$null`-Werten. Nicht benötigte Review-Pfade sind **nicht vorhanden**, statt vorhanden-leer. Fremde Variablen bleiben erhalten.
- `finally` stellt nach dem kurzen Launch-Fenster jeden ursprünglichen Eintrag inklusive `''` wieder her, entfernt zuvor nicht vorhandene Einträge wirklich und läuft auch bei Startfehler. Keine Änderung an Benutzer-/Systemumgebung, Systemlautstärke, Guard, produktiven Profilen oder Saves. PS 7.4 bleibt für nichtleere Ausgangswerte möglich; falls ein vorhandener leerer Wert auf einer Version vor 7.5 restauriert werden müsste, Abbruch vor Mutation (dort ist `Set-Item` mit leerem Wert nicht zuverlässig). Tatsächlich geprüft wurde die installierte Version 7.7/.NET11.
- Beide Runner verlangen einen **absoluten lokalen, neuen** benannten Review-Root (`e191-native-*` bzw. `e226-*`) direkt in einem bereits vorhandenen Elternverzeichnis ohne Reparse-Weiterleitung. Der gemeinsame unveränderte `New-EisplanetTestWorld` schreibt den markierten Review-Root; E234 prüft anschließend nativ. Bestehende Belege/Spielprozesse werden nicht übernommen. E191 nutzt sein eigenes Profil nur für die zwei vorgesehenen Prepare-/Restart-Phasen, E226 getrennte Profile je A/B-Lauf. Bestehender Timeout endet nur den selbst gestarteten Prozess.
- E226 zeichnet nun ausdrücklich auch SHA256 von `assets/studio/skybox-probe/painted.wesl` und `cloud-relief.png` auf (Pflichtdateien aus dem **tatsächlich gestarteten** eingefrorenen Build). Alter E169-Logmatcher wurde durch die wirkliche B-Zeile `REVIEW E226 existing Studio E235 clear reference over original Skybox:` ersetzt. B verlangt die E235-Zeile **und** den tatsächlichen `candidate=true`-Frame, A verlangt `candidate=false` **ohne** E235-Zeile. Alle bestehenden Szenen-/Kamera-/Frame-/PNG-/Fehler-/Messdatenchecks bleiben erforderlich. Kein Schluss auf Bildqualität oder auf die tatsächliche Stärke des sichtbaren Himmelspasses aus dieser Logzeile allein.

## Explizite spätere native Aufrufe (nur zugewiesener exklusiver GPU-Slot)

E191: Der [Cozy-Gate-Beleg](E191-cozy-review-gate.md) beschreibt die eigentliche Semantik-/Paper-/Ink-Prüfung. **Der neue Runner-Schalter ersetzt die frühere manuell vorangestellte Umgebungsvariable aus jenem Beleg.** Ohne Schalter läuft ausschließlich das ursprüngliche Legacy-Gate; eine geerbte Cozy-Variable wird absichtlich nicht übernommen. Nur `-CozyHomeCapture -Size 1280x720` ist für die drei Home-PNGs in der kalibrierten Layoutgröße zulässig, nicht für Settings, Draft oder Report. Beide Phasen müssen wie zuvor den richtigen Screenshotanzahl-/Pixel-Gate-Receipt sowie zusätzlich `cozy_home_capture=passed` im Opt-in liefern. Unerwarteter Cozy-Receipt im Legacy-Lauf, fehlender Marker oder andere Opt-in-Resolution führen zum Abbruch, nicht zu einem automatischen Fallback.

```powershell
& .\tools\review_e191_local.ps1 `
    -Executable 'C:\qa\frozen\eisplanet.exe' `
    -ExpectedSha '<SHA256 der EXE>' `
    -ReviewRoot 'C:\qa\e191-native-cozy-neu' `
    -Size 1280x720 -CozyHomeCapture
```

E226: ein einziges Rim-A/B-Paar ohne Sequenz, wenn dies die zugewiesene repräsentative Prüfung ist; keine unnötigen ABBA-, Bewegungs- oder Performance-Serien. `-Sequence` ist weiterhin ausschließlich mit `-Shots motion` zulässig und setzt dann einen expliziten isolierten Sequenzpfad. Normaler Rim-Aufruf lässt `EISPLANET_REVIEW_SEQUENCE` auch bei einem vorhandenen alten/leeren Elternwert vollständig weg.

```powershell
& .\tools\review_e226.ps1 `
    -Exe 'C:\qa\frozen\eisplanet.exe' `
    -ExpectedSha '<SHA256 der EXE>' -Commit '<exakter Build-Commit>' `
    -RunDir 'C:\qa\e226-rim-neu' -Shots rim -Size 1280x720 -Frames 900
```

## CPU-only Regression – tatsächlich ausgeführt

PowerShell-Parser für beide realen Dateien fehlerfrei. Für die Funktionsprüfungen wurden die **echten AST-Funktions-/Assignment-/Guard-Knoten aus diesen Dateien** geladen, nicht die Spielrunner als Ganzes ausgeführt. Damit konnten dieselben isolierten Child-Parameter ohne Root-/Profilanlage geprüft werden. Keine Spiel-EXE aufgerufen. Vier versteckte `pwsh.exe -NoProfile -NonInteractive`-Mock-Children haben tatsächliche OS-Child-Umgebung ausgelesen und bei erfolgreichem vollständigem Vergleich Exit 0 geliefert:

| Tatsächlicher Mock-Child | Ergebnis | Geprüfte Isolation/Flow |
|---|---|---|
| E191 Prepare, Legacy | Exit 0 | Kein erbliches Cozy, Demo/Start/Sequenz, fremdes E226/Lunex oder Asset-Override |
| E191 Restart, Cozy explizit | Exit 0 | Cozy `1` und Restart, nur tatsächlich gewählte Settings/Review-Variablen |
| E226 A, Rim ohne Sequenz | Exit 0 | Art `0`, Review `art:rim`; selbst geerbte leere Sequenz tatsächlich absent |
| E226 B, Motion mit expliziter Sequenz | Exit 0 | Art `1`, Review `art:motion`, exakt der gemockte explizite Sequenzpfad |

Die optionale Motion-Verzeichniserzeugung wurde für diesen Test durch ein reines `New-Item`-Mock-Resultat ersetzt; weder Testprofile noch Sequenz-/Review-Ordner angelegt. Nach jedem Child-Start und zusätzlich nach je einem simulierten Launch-Fehler beider Runner stimmten Anwesenheit, leerer Wert und nichtleerer Wert der zuvor gesetzten Variablen exakt; zuvor abwesende Einträge blieben abwesend, unbeteiligter Sentinel unverändert. Kein Game gestartet/gestoppt, keine Eingabe/GPU/Cargo. Die beiden alten E191-Funktions-Receipts [prepare.ok](E191-native-769cc64/prepare.ok) und [restart.ok](E191-native-769cc64/restart.ok) enthalten noch **keinen** Pixel-Gate-Receipt; die aktuelle Runner-Prüfung lehnt sie in Legacy und Cozy korrekt ab. Ergänzte Mock-Receipt-Tokens prüfen ausschließlich Parser-Positiv/-Negativfälle (richtige Anzahl je Phase, richtige Mode-Quittung, fehlende Pixel-/Anzahlquittung); keine erfundenen nativen Gate-Ergebnisse.

Die tatsächlichen archivierten A/B-Frame- und Sky-Zeilen aus [326bfc4/audit.json](../review/e226/326bfc4/audit.json) bestehen den neuen E226-Matcher. Alte E169-Zeile allein, fehlende B-Zeile, B-Zeile in A, falsches Candidate-Flag und Sky-Zeile ohne Frame werden abgelehnt. Beide Pflichtdatei-Hashes wurden lesend aus diesem Quellstand ermittelt und stimmen mit der damaligen echten Rim-A/B-Asset-Quittung überein:

| Asset (relativ zu `assets/`) | SHA256 |
|---|---|
| `studio/skybox-probe/painted.wesl` | `8D36D9FEE7BEE79E3C1BC48C9072C04AA071C5C4D3F63109A36CA9AEE8416BEF` |
| `studio/skybox-probe/cloud-relief.png` | `54A41E905C6A526F8F16E57A8790391C73F521F51D628975A5EC649D25BF759A` |

59 erfolgreiche Parser-/Mock-/Receipt-/Guard-Assertions insgesamt (13 erster Durchlauf, 35 Fortsetzung, 11 Root-Preflights; ältere E191-Belege korrekt als funktional-only statt positives Pixel-Gate eingeordnet). Beide Root-Preflights verweigern relativ, bestehenden Beleg, fehlenden Elternordner und falsches Präfix, akzeptieren die korrekte noch nicht vorhandene absolute Variante **nur im Preflight**; abschließend bestätigt, dass nichts angelegt wurde. Ausdrücklicher Cozy-Schalter verweigert Ultrawide, `-Sequence` verweigert Rim. `git diff --check` sauber. Kein neuer nativer Sicht-, Audio-, Framerate- oder Gesamt-Abnahmenachweis. Der zuvor echte E226-Scratch-A/B-Nachweis bleibt unverändert; tatsächliche neue Cozy-Home- und E226-Qualitätsproben sind weiterhin Koordinatoraufgabe.
