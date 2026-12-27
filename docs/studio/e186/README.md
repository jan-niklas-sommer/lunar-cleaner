# E186 — Sicherer lokaler Playtest-Updater

Separates Windows-Werkzeug für **ausdrücklich ausgewählte lokale E171-ZIPs**. Kein Netzwerkabruf, keine automatische Veröffentlichung, kein Admin-Installer, kein Spielstart, keine Änderung von Save-System oder zentraler Spiellogik. Das Paket wird vollständig geprüft, vor der Änderung angezeigt und neben der bisherigen Version installiert. Der aktuelle Versionszeiger wird zuletzt atomar gewechselt.

## Benutzung

PowerShell 7 auf Windows. Vorab die SHA256-Prüfsumme der **genau ausgewählten ZIP** über einen getrennten, vertrauenswürdigen Weg vom Buildverantwortlichen erhalten. Nicht selbst aus einem unbekannten Archiv berechnen und als Herkunftsnachweis ausgeben; auch eine beiliegende unbestätigte `LATEST.json` begründet kein Vertrauen.

~~~powershell
$archive = 'C:\Downloads\Eisplanet-0.1.0-...-win-x64.zip'
$trustedSHA = Read-Host 'Separat erhaltene SHA256'
$root = 'C:\Games\Eisplanet Playtests'

# Erst Vorschau (auch ohne vorhandenen Installationsordner)
pwsh -File tools/studio/update/Update-Playtest.ps1 `
  -Action Preview -InstallRoot $root -Archive $archive -ExpectedSha256 $trustedSHA

# Nur wenn Vorschau, Herkunft und Version stimmen; interaktive Bestätigung folgt.
pwsh -File tools/studio/update/Update-Playtest.ps1 `
  -Action Install -InstallRoot $root -Archive $archive -ExpectedSha256 $trustedSHA -Apply

# Aktuell ausgewählte Version inkl. Pfad zum manuellen Paketstarter
pwsh -File tools/studio/update/Update-Playtest.ps1 -Action Status -InstallRoot $root

# Vorherige Version zuerst anzeigen, dann bewusst auswählen
pwsh -File tools/studio/update/Update-Playtest.ps1 -Action Rollback -InstallRoot $root
pwsh -File tools/studio/update/Update-Playtest.ps1 -Action Rollback -InstallRoot $root -Apply

# Nach Unterbrechung zuerst anzeigen, dann Wiederherstellung bestätigen
pwsh -File tools/studio/update/Update-Playtest.ps1 -Action Recover -InstallRoot $root
pwsh -File tools/studio/update/Update-Playtest.ps1 -Action Recover -InstallRoot $root -Apply
~~~

`Install`, `Rollback` und `Recover` ohne `-Apply` sind nur Vorschau. `-WhatIf` ändert nichts. `-Confirm:$false` ist für bewusst autorisierte Automatisierung/Testproben; im manuellen Ablauf Bestätigung lesen und beantworten. `-AllowSameVersion` erlaubt ausdrücklich ein anderes Paket mit gleichem SemVer-Stand, `-AllowDowngrade` ausdrücklich einen niedrigeren Stand. Identisches bereits aktives Archiv bleibt No-op. Git-Hashes haben keine zeitliche Sortierung: Bei gleicher Version/anderem Commit wird keine Neuheit behauptet. Rückwärtskompatibilität von echten Spielständen ist Aufgabe der Spielversion/Kernteams; der Updater ändert oder migriert nie persönliche Daten.

**Manuelles Spielen:** `Status` zeigt den Pfad zu `packages/p-<Archiv-SHA256>/Play-Eisplanet.cmd`. Den angezeigten E171-Starter bewusst aufrufen. Das Werkzeug ruft weder diesen Starter noch ein anderes Skript/EXE aus dem ZIP auf. Ein vorhandener manueller Spielordner wird nicht übernommen; bei Migration einen neuen verwalteten Ordner neben dem alten wählen und das vertrauenswürdige alte Paket als erste Version installieren. Von einer laufenden Standard-Spiel-EXE namens `eisplanet.exe` wird jede Änderungsoperation abgewiesen; keine fremden Prozesse werden beendet.

## Vertrag und Fehlerbehandlung

| Bereich | Verhalten |
| --- | --- |
| Herkunft | Expliziter lokaler ZIP-Pfad und getrennt bereitgestellte 64-stellige SHA256. Offener, nur lesender Archiv-Handle bleibt bis nach der Prüfung/Entpackung gehalten. Kein Prüfsummenabruf aus Kandidat, kein Netzwerk. |
| Inhalt | E171-Schema `eisplanet.local-playtest/v1`, Projekt, Commit, SemVer, gelocktes Windows-x64-Release, verlangte Runtime-Dateien. Vollständige exakte Namens-/Größen-/SHA256-Übereinstimmung, doppelte JSON-/ZIP-/Manifestpfade, unerlaubte ZIP-Inhalte und zusätzliche Payload-Dateien abweisen. Verifizierungsgrenzen: 25.000 Einträge, 4 GiB ZIP, 8 GiB entpackte Payload, Einzeldatei 2 GiB und Manifest 16 MiB. |
| Windows-Pfade | Nur lokale Laufwerke; kanonische relative ZIP-Pfade, keine absoluten oder Elternpfade, Laufwerks-/ADS-Pfade, NUL-Zeichen, reservierte Gerätenamen inklusive getarnter Varianten, Symlinks/Junctions/Reparse-Einträge oder Groß-/Kleinschreib-Kollisionen. Datei-/Ordnerkonflikte abweisen. Entpackung manuell per `CreateNew` in frisches GUID-Staging, keine blind ausgeführte Archiv-Extraktion. Alle installierten Dateien und Verzeichnisse anschließend erneut prüfen. |
| Besitzgrenze | Neues/noch leeres Ziel oder vorhandener eigener Marker `.e186-root.json`; fremde nicht verwaltete Ordner und echte Save-/Settings-/System-/Checkout-Pfade werden abgewiesen. Installations- und ZIP-Pfade dürfen nicht überlappen. Ein exklusiver Prozess-Lock verhindert konkurrierende Updater; Busy-Prüfung erneut unmittelbar vor Auswahl. |
| Transaktion | Kandidat in `staging/<GUID>`, Journal `transactions/<GUID>.json`; nach vollständiger Prüfung atomar in `packages/p-<vollständiger Archivhash>` verschieben. Bestehende geprüfte Versionen niemals überschreiben. `CURRENT.json` wird erst danach per gleicher Volume-Umbenennung bzw. File.Replace mit eindeutigem Backup unter `states/` gewechselt. |
| Unterbrechung | Vor Auswahl bleibt CURRENT unverändert, auch bei vollständigem unselektiertem Paket. `Recover` verifiziert Zeiger/Backup und legt ausschließlich dokumentierte unvollständige eigene Stages nach `quarantine/` und ihre Journale nach `history/`. Kein automatisches Aktivieren eines unbekannten vollständigen Ordners; Wiederverwendung erst bei erneuter expliziter Prüfung desselben vertrauenswürdigen ZIPs. Unbekannte Journale/Dateien bleiben unangetastet. |
| Rollback | Manifest-Hash der früher akzeptierten Archividentität und alle installierten Dateien werden erneut geprüft, erst dann Auswahl tauschen. Bei defektem CURRENT oder aktiver Version nur eine verifizierte vorherige Auswahl aus gültigem Zeiger/Backup wiederherstellen, kein chronologisches Raten in Paketordnern. |

Verwaltungsschema:

- `.e186-root.json`: `eisplanet.playtest-root/v1`, Install-UUID.
- `CURRENT.json`: `eisplanet.playtest-selection/v1`, Generation, aktiver und vorheriger Identitätsdatensatz (Archiv-/Manifest-SHA, Version, Commit, Datei-/Bytezahl); keine absoluten Pfade/Geheimnisse.
- Jeder Paket-ID entspricht ausschließlich `packages/p-<Archiv-SHA256>`. Paketinhalt und ursprüngliches E171-Manifest bleiben unverändert.
- `transactions/`, `history/`, `states/`, `staging/`, `quarantine/`: ausschließlich lokale Verwaltungsdaten. Es gibt keine automatische Löschung alter Pakete, unbekannter Ordner oder Spielerdateien.

**Sicherheitsgrenzen:** Der externe Hash verankert die konkreten erwarteten Bytes, ist selbst keine Signatur. Herkunft des getrennt erhaltenen Hashs liegt beim Anwender. Keine Sandbox für bösartige Programme und keine Authentizitätsgarantie bei kompromittierter lokaler Benutzerumgebung, absichtlich manipuliertem lokalen Versionszeiger plus Payload oder nicht vertrauenswürdig kommuniziertem Hash. Die Dateisperre koordiniert E186, nicht einen beliebig umbenannten fremden Prozess. Auch bei einer Start-Race bleiben ältere Versionen side-by-side unverändert. Festplatten-/Stromausfall kann einzelne Verwaltungsdateien beschädigen; Recovery arbeitet nur mit validierbaren Backups. Das Spiel schreibt bei manueller Ausführung in sein übliches Nutzerprofil; der Updater selbst hat keine Schreiboperation dort.

## Abnahme

Reproduzierbarer Test mit den **zwei echten, bereits in E171 gebauten/abgenommenen ZIPs** (Version 0.1.0, Commit d9bbde3; gleicher Payload, verschiedene Archiv-/Manifestidentitäten). Die vertrauenswürdigen erwarteten Hashwerte stammen aus den vorher akzeptierten E171-Belegen [erstes Paket](../e171/fault-summary.json) und [zweites Paket](../e171/package-summary.json), nicht aus dem ZIP selbst:

~~~powershell
$p = 'C:\dev\Eisplanet Playtest Packages'
$a = Get-Content docs/studio/e171/fault-summary.json -Raw | ConvertFrom-Json
$b = Get-Content docs/studio/e171/package-summary.json -Raw | ConvertFrom-Json
pwsh -File tools/studio/update/Test-PlaytestUpdater.ps1 `
  -FirstArchive "$p\$($a.previous).zip" -FirstSha256 $a.before.archive `
  -SecondArchive "$p\$($b.second).zip" -SecondSha256 $b.second_archive_sha256 `
  -ProofDirectory 'C:\dev\eisplanet-studio-update-proof\E186 Neue Probe'
~~~

Die Prüfprozedur verwendet ausschließlich neue lokale Ordner mit Leerzeichen, selbst erzeugte Save-/Settings-Sentinels (keine echten Spielstände), korrumpierte **Kopie** eines echten ZIPs, kleine ZIP-Angriffsfixtures, einen selbst gestarteten inerten Windows-Prozess mit dem beobachtbaren Namen `eisplanet.exe` (kein Spiel/GPU), die echte E186-Transaktionsbibliothek mit deterministischen Abbruchhooks sowie die reale CLI mit expliziter Bestätigung. Sie startet kein Paket-Programm. Nach Tests werden die vorherigen Quellarchive, beide tatsächlich entpackten Pakete und die Save-/Settings-Sentinels erneut vollständig nachgeprüft.

Der vollständige Workspace-/Native-Spielstart der E171-Ausgabe aus einem Pfad mit Leerzeichen wurde bereits mit dem unveränderten EXE in [E171s nativer Releaseprobe](../e171/README.md) nachgewiesen. E186 testet zusätzlich den vertrauenswürdigen Transport und das lokale Umschalten, nicht erneut Spiellogik, Audio, Grafik oder Host/Gast. Die manuellen Playtests bleiben separat.

**R1 und abschließende gehärtete R2-Probe vollständig bestanden.** [Ausführlicher echter R2-Testbericht](test-summary.json) · [Fünf ergänzende Parser-/Manifest-Randfälle](manifest-edge-tests.json).

| Prüfung | Gemessenes/erreichtes Ergebnis |
| --- | --- |
| SemVer und Herkunft | 7 SemVer-Prüffälle; falsche getrennte SHA abgewiesen; gleich große Änderung an tatsächlicher `assets/balancing.toml` selbst bei für das Angriffsfixture neu berechnetem Archivhash durch inneren Manifesthash erkannt. |
| Pfad/ZIP | 8 ZIP-Angriffsfixtures: Elternpfad, absoluter Pfad, Backslash-Pfad, Gerätename, Gerätealias mit Leerzeichen, Punkt-/Leerzeichenalias, ZIP-Symlink, Groß-/Kleinschreib-Duplikat; alle abgelehnt. Zusätzlich 5 Parser-/Manifestprüfungen: doppelte JSON-Eigenschaft, Verzeichnis-Casing, Datei-/Ordnerkonflikt, zusätzliche EXE, Einzeldatei-Größenlimit. |
| Bestätigung | Vorschau/WhatIf schrieben nichts; unverwalteter Ordner und geschütztes synthetisches Nutzerprofil abgelehnt; gleichversioniertes anderes ZIP ohne explizites Opt-in abgelehnt. Identisches bereits aktives Paket No-op. |
| Laufendes Spiel und Konkurrenz | Reale exklusive Dateisperre weist parallelen Updater ab; realer inerter Prozess namens `eisplanet.exe` blieb während abgewiesenem Update nachweislich am Leben. Der Test beendete anschließend ausschließlich seinen eigenen Sentinel. |
| Unterbrechung | Abbruch nach erster extrahierter Datei: aktiver Hash unverändert, Recovery-Vorschau ohne Writes, bestätigte Quarantäne der eigenen Teilentpackung. Abbruch nach vollständigem Kandidaten, vor CURRENT-Wechsel: bisherige Auswahl bleibt, vollständig geprüftes Paket nicht aktiviert; Recovery archiviert Journal, eine spätere separat verifizierte/ausdrücklich bestätigte Installation kann das unveränderte Paket wiederverwenden. |
| Auswahl/Rollback/Recovery | Erstes und zweites echte ZIP zu je 2.022 Nutzdateien, getrennte SHA-Ordner. Auswahl Generation 1 → 2 → Rollback 3. Danach absichtlich unlesbarer synthetischer CURRENT: aus geprüftem Backup beide aktiven/vorherigen Datensätze wiederhergestellt, beide Pakete erneut bytegeprüft, keine Version gelöscht. |
| Nutzerdaten | Beide Quell-ZIPs unverändert; synthetischer Save und Settings vor/nach vollständiger Kette je derselbe SHA256. Kein Spielstart und kein Netzwerk. |

Die lokalen umfangreichen entpackten Testdaten liegen außerhalb von Git in `C:\dev\eisplanet-studio-update-proof\E186 R2`. Der Testbericht enthält nur Prüfdaten und synthetische Pfade/IDs, keine echten privaten Spielstände. E171s abgenommenes Release wurde nicht neu gebaut oder verändert.

**Übergabe E190/E191:** E190 kann die lokale CLI und ihre reproduzierbare Probe zusammen mit E171 verlinken; E191 kann für eine spätere produktive Versionsanzeige `CURRENT.json` lesen und die Paket-ID im verwalteten Stamm auflösen. Vor einem optionalen produktiven Starter/Launcher muss das Kernteam dessen eigene Versions- und Save-Kompatibilität bewerten; E186 startet absichtlich nichts. Die lokale Produktintegration, zentrale Benutzerprofile, Netzwerk, Balancing, Cargo/CI sowie Veröffentlichungen bleiben außerhalb dieses Tickets.
