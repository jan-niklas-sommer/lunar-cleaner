# E271 – separater Waldplanet-Kandidat, noch kein Release

Der bestehende E171-Produktbuild baut weiterhin den historischen --bin eisplanet;
dieser bleibt bis zur freigegebenen echten End-to-End-Abnahme unverändert.
Kein alter ZIP-/Launcher-Nachweis wird als neuer Wald-Nachweis umgelabelt.
E271 archiviert später den tatsächlich letzten verifiziert startbaren Legacy-
Stand mit unveränderlicher Remote-Referenz und realer Startanweisung;
vorhandene Saves und historische Referenzen bleiben unangetastet.

Erst nach Jan's Freigabe und in EINEM sauber integrierten, gepinnten Commit
kurz Schreibphasen serialisieren. Nur vorhandenen expliziten Target-Cache nutzen,
keinen zusätzlichen Worktree. Die vorhandene neue Example-Entry kann für den
tatsächlichen Kandidaten einmal mit cargo build --locked --release --example
forest_planet_global_play --target x86_64-pc-windows-msvc (expliziter vorhandener
--target-dir, begrenzte Jobs, nach Möglichkeit --offline) gebaut werden.
Kein Release-Standardziel ändern, bevor echte neue Menü-/Save-/Coop-Sitzung
belegt ist. Später denselben abgenommenen Entry als einzige Produktbinärdatei
registrieren; Dev-/Review-Beispiele nicht als separaten Spielmodus anbieten.

Isoliertes explizites frisches Laufzeitasset-Ziel:
- python -B tools/forest_fleet_assets.py --rev <commit> --out <new-runtime-assets> --fieldbook --weather
- gleiche Flags --verify-only; --owner-trees ausschließlich wenn E244/E281 dafür tatsächlich freigegeben.
- python -B tools/forest_candidate_assets.py --repo . --source-commit <commit> --manifest <new-runtime-assets>/forest/asset-manifest.json

Der unabhängige neue Prüfer nutzt den vorhandenen originalen Git/Blob/Hash-
und Pfadschutz, verlangt zusätzlich alle exakten Flotten-GLBs/Engine-
Originale und Pflichtassets, Feldbuch-/Sound-/Wetterprofile. Sein Ergebnis
heißt ausdrücklich assets_verified_only, nicht native Abnahme.

Der spätere einmalige Kandidatenstarter nutzt dieselbe abgenommene
Feldbuch-Single-Session mit eindeutig separaten privaten .forest-globe-checkpoint
Normal-Slots, ausdrücklich aktuellem lokalen Scope beim Host, ohne alte
Sandbox-/Proof-/Legacy-Env und ohne vorhandene persönliche Daten. EXE/Manifest/
Lizenzen/Assets aus exakt diesem Build und nach bestehender E171-Regel
prüfen. Native Sicht/Ton/Steuerung, tatsächliches Save/Continue/Guest/Rejoin,
voller Gameplay-/Wirtschaftspfad und Referenzhardware bleiben E250/E271.
Eine tatsächliche Release-Umschaltung oder Verpackung ist hier nicht erfolgt.

Die ausdrueckliche Feldbuch-Closure enthaelt nun auch sieben exakt getrackte Originaltondateien fuer die vier konfigurierten Spaetwerkzeuge und deren Kontaktkategorien. Die alte Vorschau ohne --fieldbook bleibt unveraendert. Audio- und native Wirkungspruefung weiterhin aufgeschoben. Standardprofil aus balancing.toml; keine stillschweigende Kampagnenprofilwahl.


### Expliziter unveränderlicher Release-Asset-Vertrag (Quellstand)

Der bisherige `forest_candidate_assets.py`-Aufruf bleibt byte-/ergebnisnah unverändert; die offene reale Abnahme wird nicht als erledigt ausgegeben. Für den neuen echten ausgewählten Normal+HD+Station-Kandidaten nach Auflösung des exakten Main-Commits ist zusätzlich **explizit** `--release-contract normal-station-hd --owner-trees` vorgesehen. Alternativ prüft `--release-contract fieldbook` den bisherigen echten Feldbuch-Assetumfang ohne neue Station-Pin-Pflicht. Keines dieser Flags ändert Spielformat, startet das Spiel oder packt Dateien.

```powershell
python -B tools/forest_candidate_assets.py --repo . --source-commit <exact-commit> --manifest <isolated-runtime-assets>/forest/asset-manifest.json --owner-trees --release-contract normal-station-hd
```

Dieser zweite unabhängige Lesepass rekonstruiert aus dem unveränderlichen Git-Tree und der bekannten bestehenden Feldbuch-/Wetter-/Fleet-Auswahl den exakten erforderlichen Bestand **einschließlich** nicht separat als Pflichtliste geführter originaler Modelle, sämtlicher Werkzeuge/Spieler/Schwimmmodelle, echter HUD-/Shader-/Asset-Payloads. Er ermittelt ausschließlich tatsächlich ausgewählte GLB-Dateien, liest deren begrenzte Original-JSON-Header von der bereits anhand Hash/Git-Blob geprüften Staging-Wurzel und prüft jede lokale Bild-/Buffer-URI, die dazugehörige ausgewählte Quelldatei und deren tatsächlichen Runtime-Zielpfad. Fehlende Manifestzeilen, fehlende abhängige Texturen, fremde/stale Runtime-Dateien, private/Review/Test-Ordnerbestandteile und nicht-lokale/aus dem erlaubten Quellbereich entweichende URIs werden abgewiesen. Die bereits vorhandene eigene Prüfung der 39 HD-GLBs/15 originalen Texturaliases und der 93 überlebenden Original-Natur-LODs bleibt unverändert. Keine zweite komplette Assetkopie oder erneute Vollhash-Runde nur für die URI-Prüfung.

Das Normal-Station-HD-Profil verlangt außerdem **genau die aktuellen eingefrorenen Native-Pins** des angegebenen Git-Commits (ein Base-Original, linke/rechte Workshop- und Hangar-Originale, fünf originale Fleet-Familien mit je drei LODs, insgesamt 20). Die tatsächlichen Pin-Literale werden aus dem festgelegten Quellcommit gelesen und gegen die bereits real aus Git und Staging-Dateibytes verifizierten Manifestdaten geprüft. Kein aktuelles uncommittetes Modell, falsches Modell gleicher Bezeichnung oder stilles Profil-Upgrade.

Der Bericht liefert eine getrennte, reproduzierbare Liste der einschlägigen Original-Provenienz-/Lizenzbeilagen (Fira OFL, Firing Order MIT, vorhandene Audio-, Originalmodell-, Material-, Natur-, Icon- und Ambience-Quellnachweise), einschließlich genauer Originalquell-Commits, Git-Blob, SHA-256, Bytezahl und separat namensgebundener Destination `<source-commit>/<repo-relative-path>`. Für die gepinnten HD-Bäume werden ihre tatsächlichen historischen Originaldokumente aus der gepinnten Quelle zusätzlich erfasst. Wenn bereits ein separates `LICENSES/asset-sources` im isolierten Paket existiert, kann derselbe Aufruf mit `--notice-root <package>/LICENSES/asset-sources` dessen **gesamten exakten** Inhalt und Hashes prüfen. Ohne diesen Parameter wird nur die immutable Quelldokumentenliste verifiziert; keine erfundene beigelegte Lizenz, keine Aussage über kommerzielle Rechte, keine Cargo-Abhängigkeitslizenz-Abnahme. Die bewährte E171 `Write-Licenses`-Abhängigkeitsprüfung bleibt getrennt wiederzuverwenden. Der Prüfer schreibt nichts.

Die bisherige E171-Produktbuild-Pipeline kompiliert weiterhin den historischen `--bin eisplanet`; die jüngere Waldplanet-Native-Quelle enthält noch explizite interne Entwicklungs-/Probe-Schalter und ist als heutiger Produktstandard nicht umgeschaltet. Vor einer tatsächlichen Windows-Auslieferungsumstellung sind ein wirklich startbarer, gepinnter alter Legacy-Commit mit exaktem Startbefehl/Toolchain/Saveformat als zusätzliche unveränderliche Remote-Referenz und die reale normale Feldbuch-Start-/Save-/Coop-Route zu belegen. Die schon vorhandenen 27.12. Archiv-Tags sind historische Voll-/Stash-Archive, keine neue Bestätigung des letzten startbaren Legacy-EXE-Standes. Keine alten Dateien, Archive, Paketpointer/LATEST, persönlichen Saves oder Checkout-Modi ändern. Danach denselben abgenommenen einen Produktentrypoint mit expliziter Produktionskonfiguration (keine Legacy-/Test-/Sandbox-Auswahl), exe-relativen Assets und getrennten privaten `ForestSurfaceV1`-Slots paketieren. Keine Veröffentlichung/Upload. Tatsächlicher Build, Verify der realen Paketbeilagen, Fresh/Save/Continue/Host/Join/Rejoin, native Audio/Bild/Input und Referenzperformance bleiben offene echte E271/E250-Nachweise; hier auf Jans PC nicht ausgeführt.


### Lokaler, einmalig gebauter ausgewählter Station-Kandidat (Quellcode)

Der neue **separate** Kandidaten-Packager bleibt ausdrücklich eine interne lokale Entwicklungs-/QA-Schiene. Er wird nicht automatisch ausgeführt und ersetzt weder den bisherigen E171-Produktbuild noch dessen `LATEST.json`. Zu verwenden nur auf dem dafür vorgesehenen Abnahmerechner, mit tatsächlich freiem bestehenden Target-Cache, sauberem einzigem Arbeitscheckout und einem expliziten vollständigen Git-Commit:

```powershell
pwsh -NoProfile -File tools/studio/build/Build-ForestCandidate.ps1 -Profile CompactStationHd -SourceCommit <full-commit> -OutputDirectory <separate-candidate-directory> -TargetDirectory <existing-target-cache> -Jobs 2
```

`NormalStationHd` ist die andere ausdrücklich auswählbare lokale Station mit dem bisherigen V5-Checkpoint; `CompactStationHd` selektiert stattdessen den tatsächlich neuen Compact-Extended-V5-Owner. Kein Fallback/impliziter Saveformatwechsel. Beide Kandidaten sind **nur Solo**. Kein weiterer Worktree, kein neu angelegter Target-Cache, Standard `--locked --offline`, `-Archive` ausschließlich für ausdrücklich gewünschten zusätzlichen ZIP (kein doppelter Assetbestand standardmäßig), externe Abhängigkeitsdownloads ausschließlich mit bewusstem `-AllowDependencyFetch`. Alte Release-Output-Wurzeln mit `LATEST.json` werden abgewiesen. Das Skript wird hier nicht ausgeführt.

Der Builder bindet alle Schritte an dasselbe vollständige, saubere Git-HEAD, Cargo.lock-SHA256 und die tatsächliche, erfolgreiche native Cargo-Compiler-Artifact-EXE des einen `forest_planet_global_play`-Targets. Es wird exakt eine ausführbare Datei `eisplanet.exe` in den neuen eindeutigen Kandidaten kopiert (Windows-x64-PE und System-DLL-Prüfung), nicht irgendeine ältere bereits im Target-Cache vorhandene EXE. Die tatsächliche neue Session- und Asset-Pipeline bleibt exakt die oben beschriebene Feldbuch-/Wetter-/Original-HD-Bank mit unabhängiger URI-/Pin-/Originalbyte-Verifikation. Original-Asset-Notices werden ausschließlich als exakte Binärbytes der bereits belegten Git-Blobs in die eigene `LICENSES/asset-sources`-Closure kopiert; der zweite getrennte Notice-Prüfaufruf vergleicht die tatsächliche separate Beilage erneut mit dem exakten Git-Quellcommit, ohne die großen Runtime-Assets nochmals komplett zu hashen. E171 `Write-Licenses` sammelt die tatsächlich aufgelösten Cargo-Abhängigkeitsbeilagen unverändert. Kein Nutzerpfad oder lokaler Cachepfad wird in den paketierten Prüfbericht geschrieben.

Der isolierte Kandidat enthält einen einzigen ausdrücklich auswählenden Windows-Starter (`Start-ForestCandidate.cmd` / lokale `Start-ForestCandidate.ps1`), einen fest gebundenen Profile-Descriptor, das vollständige neue SHA-256-Dateimanifest, den Asset-/Original-Notice-Bericht und einen offline lesenden `Verify-ForestCandidate.ps1` (exakte Dateien, Original-Modelle, Runtime-Asset-Ziele, Original- und Cargo-Notice-Closure). Der Starter löscht ausschließlich im **Kindprozess** alle geerbten `FOREST_*`-Entwicklungsvariablen und setzt dann die expliziten tatsächlichen Original-Station-Optionen inkl. `FOREST_OWNER_TREE_BANK=1`, `FOREST_FIELDBOOK_NORMAL_STATION_COMPACT=1/0`, Feldbuch/Configured-Heat/Wetter und die zugehörige neue private Checkpoint-Erweiterung. Industrie-/Storage-/Netzwerk-Lanes bleiben aus, keine Entwicklungsargumente. Speichern/Continue ausschließlich im eigenen, nach Paket-ID benannten echten Benutzer-Home-Unterordner `EisplanetForestCandidates` (nicht im Paket), eigener Slot `.forest-globe-checkpoint` bzw. `.forest-globe-compact-extended-checkpoint`; kein Zugriff, keine Suche oder Überschreibung anderer Alt-/Privatslots. Keine Änderung der PowerShell-Ausführungsrichtlinie, kein Installations-/Upload-Schritt. Erst nach vollständiger Dateiverifikation wird der eindeutige neue lokale Paketordner ohne Überschreibung veröffentlicht, bei explizitem `-Archive` zusätzlich die unabhängig auf Dateiinventar/Hashes geprüfte ZIP. Nie ein bestehendes Paket ersetzen.

**Status:** Implementierung der isolierten Kandidaten-Build-/Paketlogik, noch kein durchgeführter Build oder Release-/Native-Nachweis. Der Kandidaten-Wrapper ist gerade **kein** endgültiger reiner Produkt-Binärpfad; die intern kompilierte Example-Quelle enthält weiterhin historische Entwicklerzweige und soll nur durch den expliziten Kandidatenstarter gestartet werden. Das spätere einzige produktive `eisplanet`-Entrypoint- und normale Host/Guest-Setup bleiben nach echten E265/E249/E269/E270/E275- und E250-Nachweisen separat umzustellen. Auf Jans PC keine CPU-/GPU-/Cargo-/Paket- oder Installationsprüfung ausgeführt.

### Lokale Sprache des expliziten Windows-Kandidaten

Der bestehende getrennte `Start-ForestCandidate.ps1` übergibt im neuen Child-Environment zusätzlich `FOREST_BOOK_LANGUAGE_FILE` auf `language.forest-language` im bereits vorhandenen privaten kandidatenbezogenen `$saveDir`. Das ist eine vom eindeutigen Spielcheckpoint getrennte Datei, ihr Pfad erhält die bestehende No-Reparse-/Regular-File-Prüfung. Das Native-Feldbuch prüft den eigenen kleinen exakten Marker und schreibt erstmals ausschließlich nach einem tatsächlich akzeptierten Sprachwechsel. Der Starter schreibt weder den Marker noch alte Einstellungen/Spielstände. Kandidaten-ID, Asset-/EXE-/Manifestverträge und explizite Solo-Auswahl bleiben unverändert. Quellarbeit ohne Start/Build/Test; reale sichere Wiederaufnahme der lokalen Sprache als Teil von E265/E271/E250 prüfen.


### Explizite kombinierte Originalstations-Kandidaten (Solo-V6)

Zusätzlich zu `NormalStationHd` und `CompactStationHd` selektieren die zwei neuen Kandidatenprofile ausschließlich die tatsächlich vorhandene Normal+HD+Station-Solo-Route mit kombiniertem Industrie-/Speicherstrom-Owner. Der Starter prüft das neu ausgewählte Profil in Descriptor, Paket-ID und Manifest wie bisher, entfernt alle geerbten `FOREST_*`-Überschreibungen im Kindprozess und setzt explizit gemeinsam `FOREST_FIELDBOOK_NORMAL_STATION_INDUSTRY=1`, `FOREST_FIELDBOOK_INDUSTRY=1` und `FOREST_FIELDBOOK_STORAGE_POWER=1`. Die beiden bisherigen reinen Stationsprofile setzen dieselben drei Flags auf `0`. Normaler Produktstart und historische Kandidaten bleiben unverändert.

| Kandidatenprofil | Exakter privater Solo-Slot-Schlüssel | Dateierweiterung |
| --- | --- | --- |
| `NormalStationHd` | `FOREST_BOOK_NORMAL_STATION_SOLO_SLOT` | `.forest-globe-checkpoint` |
| `CompactStationHd` | `FOREST_BOOK_COMPACT_STATION_SOLO_SLOT` | `.forest-globe-compact-extended-checkpoint` |
| `CombinedStationHd` | `FOREST_BOOK_COMBINED_STATION_SOLO_SLOT` | `.forest-globe-checkpoint` |
| `CompactCombinedStationHd` | `FOREST_BOOK_COMPACT_COMBINED_STATION_SOLO_SLOT` | `.forest-globe-compact-extended-checkpoint` |

Die Paket-ID enthält ausdrücklich den exakten ausgewählten Profilnamen. Ihr eigener privater Home-Unterordner hält `world.<Erweiterung>` und optional `language.forest-language` getrennt. Auch gleichlautende V5-/V6-Dateierweiterungen führen deshalb weder zu Slot-Wiederverwendung noch zu einer Migration; der tatsächliche Native-Owner prüft die eingefrorene Identität. Keine Netzwerk-/Gast-, Sandbox-, Legacy- oder alternativen Speicherpfade aktiv. Die zusätzliche Physik-/Industrie-/Fahrzeug-/Fortschrittslogik ist die bestehende tatsächliche Native-Session, kein zweiter Launcher-Modus oder Ersatzmodell. Die Kandidatenwahl erfolgt ausdrücklich beim isolierten Paketbau; kein Standardwechsel.

Quellarbeit: Starter und Selektionsvertrag angepasst, kein Build, Start, Schreiben eines Spielstands, Paketieren oder technischer/nativer Test ausgeführt. Tatsächlicher Fresh/Continue/Checkpoint, Industrie-/Station-/Fleet-/Research-Pfad, Originalasset-Schließung und native Bild-/Ton-/Input-/Performance-Abnahme bleiben reale E250/E271-Nachweise.

Der bestehende explizite `Build-ForestCandidate.ps1` akzeptiert nun auch genau diese beiden neuen Profilnamen; Beispiel (nur vorgesehener Abnahmerechner, noch nicht ausgeführt):

```powershell
pwsh -NoProfile -File tools/studio/build/Build-ForestCandidate.ps1 -Profile CompactCombinedStationHd -SourceCommit <full-commit> -OutputDirectory <separate-candidate-directory> -TargetDirectory <existing-target-cache> -Jobs 2
```

Vor Staging/Build bleibt vollständig sauberes gepinntes Git-HEAD erforderlich; der kombinierte Fall verlangt außerdem die tatsächlichen Native-Selektoren, seinen eigenen Slot, die echten gemischten Detached-/Live-Aktivierungsbelege und den vorhandenen Schema-6-Owner im Quellstand. Compact benötigt auch den tatsächlichen Compact-Fresh-/Resume-Pfad. Keine Präsenzprüfung gilt als Compiler- oder Laufzeitbeleg. Derselbe bestehende Feldbuch-/Wetter-/HD-Assetvertrag prüft unveränderliche Original-Git-/Hash-/GLB-URI-/Notice-Closure. Für beide kombinierte Varianten verlangt der Builder zusätzlich den exakten Industrieumfang; der unabhängige lokale Paketverifier prüft alle 10 Originalmodelle, 7 Original-Trimdateien und 2 Original-Roboter-Tondateien einzeln mit exakt zugeordneten Quell-/Runtime-Pfaden und gepackten Hashes. Profilname, privates Speicherformat, Paket-ID, Descriptor, Manifest, Assetbericht und Starter bleiben explizit verbunden. Kein zusätzliches Assetarchiv/kein zweiter Build, keine Ausführung, kein Produktstandardwechsel.


### Expliziter CompactExtendedNetwork-Kandidat (Original-Nicht-HD, lokale oder Trusted-LAN-Abnahme)

Als fünftes **separat beim Paketbau gewähltes** Profil gibt es jetzt `CompactExtendedNetwork`: tatsächliche vorhandene Compact-Extended-Host/Gast- und separate Compact-Extended-Solo-Owner, nicht historisches tool-only V12 und nicht HD Originalstation. Das normale Produkt-/Releaseziel bleibt unverändert. Kein zweiter Build, Runtime-Assetbestand oder Spielowner. Beispiel nur für den bereits vorgesehenen Abnahmerechner mit vorhandenem Target-Cache und sauberem exaktem Git-Commit (nicht ausgeführt):

```powershell
pwsh -NoProfile -File tools/studio/build/Build-ForestCandidate.ps1 -Profile CompactExtendedNetwork -SourceCommit <full-commit> -OutputDirectory <separate-candidate-directory> -TargetDirectory <existing-target-cache> -Jobs 2
```

Das Standardprofil dieses Kandidaten bindet im eindeutigen Paket-Descriptor und Manifest gemeinsam die tatsächliche `V10`-Gast-Werkzeugauswahl (14 echte Werkzeuge), `V11` Host-Hauch, `V13` weitere Host-Werkzeugansicht und vorhandene echte kompakte V6-Host-Fleet/bestätigte Gast-Fleet-Ansicht. V6 ist aus dem tatsächlichen neuen Compact-Netzwerkprofil mit neu gebundener immutable Fleet-Wire-Identität verfügbar, keine neue Gast-Physik oder unbeschränkte Koop-Fahrzeugbehauptung. Diese optionalen Kanäle bleiben ihrer tatsächlichen bestätigten Netz-/Szenen-/Action-Lifecycle-Gates unterworfen. Zum ausdrücklich anderen, ebenfalls fest gebundenen Prüfkandidatenbau gibt es `-GuestEquipment None|V9|V10`, `-NoHostBreathV11`, `-NoHostToolsV13` oder `-NoHostFleet`; keine dieser Optionen ändert die vier vorherigen Solo-Stationsprofile. Default-Host/Gast-Tests benötigen auf beiden PCs das gleiche echte Kandidatenpaket und dieselben ausgewählten Bedingungen. Industrie, Storage Power, Normal-HD-/Stations-/Sandbox- und alte Direct-Compact-Lanes sind ausdrücklich nicht aktiv. Lokaler gewöhnlicher Compact Extended Solo bleibt echte vorhandene separate Autorität ohne Netzwerkidentität.

Der Quellguard verlangt jetzt echte Compact-Extended-Fresh-/Host-Resume-/Gast-/Solo- und Rollenslot-/Profil-APIs; ausgewählte V9/V10, V11/V13 und V6-Fleet-Quellen werden ebenfalls vor Build/Staging geprüft. Dies sind ausdrücklich keine Compile-/Native-Belege. Der Candidate-Builder nutzt denselben originalen Staging-/Git-/GLB-URI-/Notice-Vertrag, aber **ohne `--owner-trees`** und mit bestehendem `--release-contract fieldbook` statt `normal-station-hd`. Die Nicht-HD-Natur bleibt die echte normale originale Baum-Geometriefamilie, passend zum vorliegenden nicht-HD Kollisionsprofil. Der Offline-Verifier lehnt HD-Marker, Baum-Pin-Alias und HD-Texturpfade ab und verlangt null HD-Station-Pins sowie alle exakten gewöhnlich gestagten originalen 15 Fleet-GLBs/19 Industrie-Payloads (Industrieassets werden vom bestehenden Feldbuchvertrag mitverifiziert, die Industrie-Lane bleibt aus). Dieselben bereits unabhängigen Original- und Cargo-Notice-Prüfungen werden ohne HD-Quellen ausgeführt, nicht nachträglich umgelabelt. Die vier vorhandenen HD-/Station-Solo-Profile behalten unverändert ihre exakt 20 Originalmodell-Pins, ursprünglichen HD-Nachweise und separaten privaten Slots.

Der neue Profile-Descriptor kennzeichnet `solo_only=false` ausschließlich für `CompactExtendedNetwork`; Manifest/Descriptor/Launcher/Assetbericht müssen exakt passen. Der Launcher entfernt alle geerbten `FOREST_*`-Überschreibungen im Kindprozess. Er setzt für dieses Profil die echten `FOREST_FIELDBOOK_COMPACT_EXTENDED_NETWORK=1`, `FOREST_FIELDBOOK_EXTENDED=1`, `FOREST_FIELDBOOK_CONFIGURED_HEAT=1`, `FOREST_OWNER_TREE_BANK=0`, die expliziten gewählten V10/V11/V13/V6-Bedingungen und ausschließlich diese beiden privaten Role-Slots im nach Paket-ID isolierten Benutzer-Home:

- `FOREST_BOOK_COMPACT_EXTENDED_SOLO_SLOT=solo.forest-globe-compact-extended-checkpoint`
- `FOREST_BOOK_COMPACT_EXTENDED_HOST_SLOT=host.forest-globe-compact-extended-host-checkpoint`

Ein Gast besitzt keinen lokalen Speicherowner. Beim Fortsetzen nach tatsächlichen Solo- **und** Host-Saves öffnet dieselbe verifizierte Kandidaten-ZIP ohne `-ContinueRole` die native Rollen-Auswahl (1b02a4f2). Optional erzwingt `-ContinueRole solo` oder `-ContinueRole host` die vorhandene direkte Fortsetzung. Derselbe Source-SHA allein genügt nicht: ein neu gepacktes Archiv erhält eine neue Kandidaten-ID und damit einen anderen privaten Ordner. Für E250 exakt dieselbe ZIP, Profil und ID aufbewahren und beide Rollen kalt aus dem normalen Menü fortsetzen; die spätere Produktiven-Save-Namespace darf nicht von einem Build-Nonce abhängen. Separate `language.forest-language` bleibt wie bisher. Kein alter Slot wird gesucht, migriert, überschrieben oder anders interpretiert.

**LocalOnly bleibt Standard:** `Start-ForestCandidate.cmd` startet den expliziten lokalen Kandidaten. Für den ausdrücklich gewählten vertrauenswürdigen privaten LAN-Test auf zwei PCs wird derselbe Paket-Starter manuell mit validierter tatsächlicher privater IPv4 gewählt:

```powershell
# auf dem Host, nur mit seiner tatsächlich gewählten privaten Schnittstelle
powershell.exe -NoProfile -File .\Start-ForestCandidate.ps1 -NetworkScope trusted-lan -HostIPv4 <private-RFC1918-IPv4>
# auf dem Gast, ohne Host-Bind-Adresse
powershell.exe -NoProfile -File .\Start-ForestCandidate.ps1 -NetworkScope trusted-lan
```

Keine automatische Interface-/Adresssuche, kein Hostname, Wildcard oder öffentliche IP, kein Firewall-/Portforwarding-Schritt. Der Host benötigt die echte RFC1918-Adresse; der Gast ohne HostIPv4 bekommt keinen laxer gebundenen Host (ein solcher Hostversuch wird vom bestehenden realen native Scope-Guard abgelehnt). Trusted LAN bleibt ausdrücklich unverschlüsselte vertrauenswürdige lokale Verbindung, nicht Internet-/Tunnel-Sicherheit. Einmal pro Starteraufruf wird ein frischer privater erwarteter Einladungsdateiname `invite-<guid>.forest-join` im Kandidaten-Home gewählt; nur der Pfad wird angezeigt. Der Launcher erstellt/liest den Inhalt nicht. Erst die wirklich vorbereitete native Host-Sitzung veröffentlicht die tatsächliche Einladung mit `create_new`, niemals überschreiben. Ein weiterer Hoststart im selben Prozess kann über die vorhandene native sichere neue Geschwisterdatei erfolgen; für eine eindeutig neue angezeigte Zielwahl den Starter erneut öffnen. Die aktuelle echte Einladung ausschließlich privat an den vorgesehenen Gast geben, nie den Token in Chats/Repo/Paket oder öffentlichen/cloud-synchronisierten Ablagen. Reale Einladung, Start/Continue/Rejoin, 14 Werkzeuge, V11/V13, V6-Fleet, Audio, Bild, Eingabe und Performance bleiben gruppiert zu prüfen, keine native oder Zwei-PC-Abnahme ausgeführt.


### Explizites Opt-in für die vorhandenen visuellen Kandidaten (E251–E256)

Der Starter aller fünf bereits explizit ausgewählten Kandidaten kann jetzt zusätzlich mit **`-VisualEffectsCandidate`** gestartet werden. Ohne den Schalter (einschließlich bisheriger `.cmd`-Start) bleibt der exakte vorige Child-Environment-Vertrag unverändert. Kein Asset-/Build-/Save-/Netzwerkprofilwechsel, keine beliebige Variable und keine separate Spielinstanz. Zum späteren Abnahmelauf am vorgesehenen Rechner, zum Beispiel:

```powershell
powershell.exe -NoProfile -File .\Start-ForestCandidate.ps1 -VisualEffectsCandidate
# Nur für das tatsächlich ausgewählte CompactExtendedNetwork-Paket optional zugleich die expliziten Trusted-LAN-Parameter.
```

Der Starter lässt ausschließlich diese zehn bereits im tatsächlichen nativen Visual-Owner existierenden Kandidaten zu: `FOREST_SSAO_CANDIDATE`, `FOREST_WATER_REFLECTION_CANDIDATE` (zugleich vorhandene Wet-Mirror-Quelle), `FOREST_HEAT_SHIMMER_CANDIDATE`, `FOREST_OUTDOOR_IBL_CANDIDATE`, `FOREST_COLOR_GRADING_CANDIDATE`, `FOREST_CABIN_FILL_CANDIDATE`, `FOREST_VOLUMETRIC_FOG_CANDIDATE`, `FOREST_TERRAIN_FOG_CANDIDATE`, `FOREST_CLOUD_SHADE_CANDIDATE` und `FOREST_GRAPHICS_PROFILE_CANDIDATE`, jeweils exakt `1`. Die echte gemeinsame HDR-Wasser-/Transmission-Quelle ist damit zugleich für Shimmer gewählt; Terrain Fog wird nur zusammen mit Volumetric Fog gewählt. Der bereits fest ausgewählte `FOREST_WEATHER=1` und die echten E235-Sky-Originale werden nicht ersetzt. Für dieses Opt-in prüft der Starter vor dem möglichen Launch lediglich die tatsächlichen erforderlichen Original-E176-/E235-Wetter-/Sky-Dateien sowie Ground-/Water-/Wet-Mirror-/Shimmer-Shader auf vorhanden/nicht leer/kein Reparse; die unveränderte vollständige separate Paket-Hash-/GLB-URI-Prüfung bleibt maßgeblich. Alle geerbten `FOREST_*`-Variablen werden weiterhin nur im Kindprozess entfernt.

Die initiale reale Grafikqualität bleibt **Balanced**. Die vorhandene tatsächlich angebundene Feldbuch-Grafikoption kann High/Low wählen. Das zehnte Flag verbindet auch das Detail des bestehenden gemeinsamen Tool-VFX-Pools mit derselben tatsächlichen ausgewählten Profilqualität (1/2/3, unveränderte Kontakte und MeltBudget; separate ursprüngliche explizite Developer-Obergrenze bleibt). Grading hat auch einen begrenzten Balanced-Pfad; High-only-Effekte bleiben an ihre echten Geräte-/Kamera-/Sicht-/HDR-/Viewport-/Szenen-/Weather-/Reduced-Motion-Gates und die vorhandenen Fallbacks gebunden. Ein gesetztes Kandidatenflag behauptet weder verfügbares SSAO/Reflexions-/Volumetrie-Renderresultat noch real gemessene Leistung. Keine neuen Defaults, keine gefälschte Wirkung auf alten GPU-Backends und keine zusätzliche Shader-/Renderer-/Gameplay-Implementierung im Starter-Ticket. Kein Build/Lauf/Test/Spielstand/GPU- oder CPU-Test hier ausgeführt; die optische und Performance-Abnahme erfolgt gebündelt auf der vorgesehenen Referenzhardware.


### E259 Original-E154-Zusatz im expliziten Fieldbook-Assetvertrag (Quellstand)

Alle fünf vorhandenen expliziten Kandidaten erhalten im bereits gemeinsamen `--fieldbook`-Assetvertrag genau **eine weitere externe Datei**: `assets/shaders/e154_wear_surface.wesl` → `shaders/e154_wear_surface.wesl` (Original-Git-Blob `6f1c3411e0ff6ccedb506dbfa8f23e65c6e9ff63`, 7394 Bytes). Das alte E154-Wear-Mip-Paket `assets/materials/trims/wear/wear-mask-mips.rgba8` (Original-Git-Blob `fc51e5937c13ec977613196b08e2bac025b4480b`, 1.398.100 Bytes) ist tatsächlicher `include_bytes!`-Quellbestandteil des neuen nativen Materialadapters; **keine zweite Runtime-Kopie**. Originalbeschreibung: [E154-Wear](../../assets/materials/trims/wear/README.md), Git-Blob `c6dd7a47fe507050dc57baac77d7ed74328eeac1`. Der Staging-Einstieg und der unabhängige Kandidatenprüfer verifizieren beide konkreten regulären Original-Git-Blob- und Bytepins direkt am ausgewählten Quellcommit, der normale Assetvertrag prüft die tatsächliche kopierte externe Shaderdatei wie bisher. Der Prüfbericht weist die zwei Source-Pins getrennt als `runtime_payload` wahr/falsch aus; `dry_wear_executable_embedding_verified` bleibt ausdrücklich `false`. Compiler-/Bild-/Masken-Upload-Beweise werden nicht vorgetäuscht. Historische nicht-Fieldbook-Selektionsregeln, zuvor gepinnte Pakete/Starthilfen, aktuelle Jetpack-/Industry-/Fleet-/HD-/Netz- und Speicherprofile bleiben unverändert.

Der externe Shader ist damit in der neuen Quellversion der Kandidatenpakete vollständig eingeplant. Der neue Starter führt ihn bei `-VisualEffectsCandidate` in der exakten Inputprüfung; noch **kein** `FOREST_DRY_WEAR_CANDIDATE` in der tatsächlichen Flagliste, solange NativeVisualInstall nicht registriert ist. Nach dem separaten tatsächlichen Anschluss ist dieser elfte, explizite visuelle Kandidat nur für vorhandenes High vorgesehen, mit originalen Fallbacks bei Low/Balanced. Kein zusätzliches Modellarchiv, kein neuer Renderer/Gameplayowner, kein veränderter Standardpfad. **Kein Paket erstellt, verifiziert, gestartet oder kompiliert**, keine CPU-/GPU-Tests ausgeführt.


### Expliziter lokaler Jetpack-V7-Waldplanet (E267/E271, Quellstand)

Zwei zusaetzliche explizite Kandidatennamen, **`CombinedStationJetpackHd`** und
**`CompactCombinedStationJetpackHd`**, waehlen den vorhandenen echten
Normal+HD+Station+Industry+Storage-Solo-Owner plus genau die echte gekaufte
V7-Jetpack-Faehigkeit. Die bestehende Builder/Starter/Verifier-Kette fordert
den expliziten Namen, unveraenderten vollen Quellcommit und vorhandenen
Targetcache. Kein neuer Standard, kein alternativer Renderer, keine
implizite Netzwerk- oder Altspielstand-Migration. Der alte V5/V6-/Compact
Extended Network- und optionale Grafikpfad bleibt unveraendert. Der native
bestehende Feldbuch-Owner installiert die echte originale Jetpack-Praesentation
nur im expliziten V7-Profil.

* `CombinedStationJetpackHd`: eigener privater Slot
  `FOREST_BOOK_JETPACK_SOLO_SLOT`, `.forest-globe-checkpoint` (V7).
* `CompactCombinedStationJetpackHd`: eigener privater Slot
  `FOREST_BOOK_COMPACT_JETPACK_SOLO_SLOT`,
  `.forest-globe-compact-extended-checkpoint` (V7).

Starter und Offline-Pruefer verlangen die gleiche genaue V7-Deskriptor- und
Manifestfaehigkeit `{schema:7,local_only:true,slot_key:...}`. Die bereits
vorhandene unveraenderliche Paket-ID trennt die privaten Slot-Pfade von jedem
alten Paket; alle geerbten `FOREST_*`-Variablen werden nur im Kindprozess
entfernt. Nur fuer diese zwei Profile kommt `FOREST_FIELDBOOK_JETPACK=1` hinzu.
Kein Host-/Guest-/Trusted-LAN-Schalter bei diesem lokalen Profil; der vorhandene
`-VisualEffectsCandidate` bleibt unabhaengig optional.

Der gemeinsame Fieldbook-Assetvertrag und eigene V7-Paketpruefung verlangen
die sieben echten Originalpayloads: das Katalogbild, die drei originalen
Jetpack-PCM-WAVs und die drei vorhandenen originalen Cozy-GLB-LODs. Die
jeweiligen Git-Quelle/Runtime-Pfade, tatsaechlichen Bytes und SHA-256 sowie die
Originalquellenhinweise (`assets/ui/catalog/QUELLE.md`,
`assets/models/jetpack/README.md`, `assets/audio/world/CREDITS.md`,
`art/claude-cozy/infrastructure/README.md`) werden durch die vorhandene exakte
unabhaengige Asset-/Notice-Verifikation geprueft. Der Starter waehlt nur diese
echten Dateien und prueft vorhanden/nicht leer/kein Reparse; die native
Werkbank prueft tatsaechlich geladene LOD0- und PCM-Quellen vor dem Kauf.
Kein doppeltes GLB oder zweites Overlay, keine Rechte- oder native
Abnahmebehauptung. **Kein Build/Paket/Lauf/Test/Upload** hier durchgefuehrt;
die spaetere gebuendelte echte Spielstand-/Continue-/Kauf-/Schub-/Audio-/Bild-
und Performance-Abnahme bleibt E250/E271.


### E270 Original-Firing-Order-Kabinenpaar-Closure

Der gemeinsame explizite Fieldbook-Vertrag aller aktuell vorhandenen Kandidaten erhält exakt die acht schon vorhandenen Original-Payloads `assets/audio/engines/{road/g_klasse,air/cessna,road/unimog,air/hovercraft}_{idle,load}_cabin.wav` an demselben relativen `audio/engines/...`-Runtimepfad. Je 259244 Bytes, zusammen 2.073.952 Bytes; die [aktuelle Original-Header-/Git-Pin-Tabelle](E270-current-audio.md#e270-originale-cabin-perspektive--tatsächlicher-einzelner-seatsource) nennt alle acht tatsächlichen Original-Git-Blobs. Nur explizite `--fieldbook`-Selektion, bisherige Nicht-Fieldbook-Auswahl, acht Outside- und drei UFO-Loops (`fleet_engine_cues`) bleiben unverändert; keine neu erzeugte Engine, keine `.wav.json`-Runtimekopie, keine neue Modus- oder Startoption. Stage verweigert nicht exakt passende Original-Git-Pins; der vorhandene unabhängige Assetverifier prüft tatsächliche Datei-, Source- und Runtime-Hashes; `fleet_engine_cabin_cues=8` und `fleet_engine_cabin_original_pins` mit exakten acht echten Pfad-/Blob-/Bytezeilen, verpflichtend im Builder und vom eigenen Paket-Verify nochmals konkret geprüft. Bestehende Industry-/Jetpack-/HD-/Netz- und Speicherprofile unverändert. In der tatsächlichen nativen Quelle nutzt nur der eine bereits vorhandene lokale Fieldbook-Cockpit-SeatSource das passende Cabinetake, mit gemeinsamem Playhead und weichem Blend, kein weiterer Audioowner. Keine Paketerstellung, kein Start, kein Compile, keine Soundausgabe oder Tests. Aktuelle echte Hör-/Performance-/Gesamtmix-Abnahme mit E250/E270 offen.


### Explizites CompactExtendedIndustryV15-Netzpaket (E249/E268/E271, Quellstand)

`CompactExtendedIndustryV15` ist ein **separat beim Paketbau gewählter Host/Gast-Kandidat**. Kein neuer Produktstandard, kein Solo-Ersatz, keine HD-Baum-/Normal-/Stations-/Storage-Power-/Jetpack-Auswahl. Der Builder verlangt am exakt sauberen Quellcommit zusätzlich die tatsächliche immutabel gesalzene V15-Identität, die echten Host-Fresh-/Host-Resume-/Gast-Fabriken, das separate `FRGLBCTP`-Checkpointformat und die reale native aktuelle physische ACK-/Dispatch-Sperre. Diese Quellguards sind keine Compiler- oder Native-Abnahme. Beispiel für den vorgesehenen Abnahmerechner, **nicht ausgeführt**:

```powershell
pwsh -NoProfile -File tools/studio/build/Build-ForestCandidate.ps1 -Profile CompactExtendedIndustryV15 -SourceCommit <full-commit> -OutputDirectory <separate-candidate-directory> -TargetDirectory <existing-target-cache> -Jobs 2
```

Der Manifest-/Profile-Descriptor bindet für diese neue Auswahl exakt `network.industry=true`, `network.industry_topology_v15=true` (echte Pflicht-Topologie, nicht V14-Anzeige) und `host_checkpoint_extension=forest-globe-compact-extended-host-v15-checkpoint`; auch die obere `checkpoint_extension` bezeichnet ausschließlich dieses Hostformat. Alte `CompactExtendedNetwork`-Paketdescriptoren bleiben unverändert mit `industry=false`, ohne V15-Marker, alter Host- und separater Solo-Extension. Marker, Host-Extension und Rollen werden vom Starter und Offline-Verifier streng gemeinsam geprüft; ein alter Kandidat akzeptiert keine nachträglich hinzugefügte V15-Auswahl. Die optionalen V9/V10, V11/V13 und V6-Bedingungen bleiben wie im alten getrennten Netz-Kandidaten explizit verpackt; V14 wird nicht mitgewählt. Beide Rechner benötigen dieselbe verifizierte Profil-/Paket-Auswahl.

Der Starter entfernt wieder alle geerbten `FOREST_*` im Kindprozess. Er setzt nur für den neuen Kandidaten `FOREST_FIELDBOOK_INDUSTRY_TOPOLOGY_V15=1` gemeinsam mit der tatsächlichen `FOREST_FIELDBOOK_COMPACT_EXTENDED_NETWORK=1`, `FOREST_FIELDBOOK_INDUSTRY=1`, `FOREST_FIELDBOOK_CONFIGURED_HEAT=1` und dem bereits vorhandenen expliziten Extended-Feldbuch; die alten Direct-Compact-, HD-, Station-, Storage- und sonstigen Fremdprofil-Flags bleiben aus. Ausschließlich dieser eigene Host-Speicherplatz im privaten nach Paket-ID isolierten Benutzerordner:

- `FOREST_BOOK_COMPACT_INDUSTRY_V15_HOST_SLOT=host.forest-globe-compact-extended-host-v15-checkpoint`
- **Kein** `FOREST_BOOK_COMPACT_EXTENDED_SOLO_SLOT` oder alter Host-Slot; `-ContinueRole solo` wird abgelehnt. Gast hat keinen lokalen Speicherowner. `-ContinueRole host` ist optional; keine alte Slot-Suche, Migration, Umbenennung oder Überschreibung.

LocalOnly bleibt Standard; Trusted LAN mit echter expliziter RFC1918-Hostadresse und privater Einladungsdatei verwendet exakt dieselbe bestehende sichere Starterroute wie der ältere Netzwerk-Kandidat. Keine Interface-Suche, Portweiterleitung oder öffentliche IP. Der alte Kandidat und seine beiden Slots bleiben eigenständig. Der Starter schreibt weder eine Einladung noch Save-Daten selbst. Für GUI/Host-Continue/Rejoin immer dasselbe Paket samt Kandidaten-ID verwenden. Gast-Steuerung darf erst nach tatsächlich aktuell nachgewiesenen physischen Originalen und der gültigen ACK/Grant-Kette freigegeben werden; kein Ersatz durch leere, verspätete oder nur auf dem Papier vorhandene Modelle.

Der Builder verwendet denselben vollständigen `--fieldbook --weather`-Staging-Vertrag ohne `--owner-trees`, den bestehenden exakten Git-Quell-/Runtime-Inventar-/GLB-URI-/Notice-Vertrag `fieldbook`, null HD-Station-Pins/HD-Aliase, die 15 regulären Original-Fleet-GLBs und die gesamten 19 originalen Industrie-Payloads inklusive Roboter-Audio. Der Offline-Verifier fordert die Originalpfade, tatsächlichen Bytes/SHA, vollständige Asset-/Dependency-Notice-Reihen und dieselbe sealed Capability wie der Starter; kein doppeltes Assetarchiv. Der Starter prüft für V15 zusätzlich die regulären vorhandenen nichtleeren Industrie-Originaldateien, ersetzt aber ausdrücklich nicht den vollständigen Offline-Verifier.

Alle aktuellen expliziten Fieldbook-Kandidaten erhalten analog zur vorhandenen Sprachpräferenz den separaten privaten Pfad `FOREST_BOOK_AUDIO_FILE=audio.forest-audio` im selben nach Kandidaten-ID isolierten Home-Ordner. Der Starter prüft regulären unredirected Pfad, setzt die Variable nur im Kindprozess und schreibt weder Inhalt noch Werte. Nur der reale native Audio-Owner liest/speichert tatsächlich akzeptierte Einstellungen; kein Spielstand, keine Einladung und keine gemeinsame Datei zwischen Profilen/Packages.

**Offen zur gebündelten Referenzabnahme:** sauberer Build und lokale Paket-/Offline-Verifier-Prüfung; zwei-PC Start, tatsächliche strenge V15-Identität gegen alte Tickets/Slots, Host-Save/Continue und Gast-Rejoin, Originalindustrie mit nachgewiesener aktueller physischer Topologie, langsame/fehlende/entfernte Originale, ACK-vor-Grant-Race und Revocation ohne veraltete Bewegung; ausgewählte Werkzeug-/Fleet-Kanäle, Audio/Visual/Input/Performance. Kein Build, Paket, Launch, Save oder CPU-/GPU-Test auf diesem Rechner ausgeführt; `release_approved=false` bleibt.


### E270 Original-Versorgungs-PCM (separat)

Alle expliziten nativen Fieldbook-Candidates übernehmen zusätzlich **zwei** vorhandene originale CC0-Loopdateien, getrennt vom bisherigen 19-Payload-Industrie-Report: `audio/world/charge.wav` (144044 Bytes, Git `05fb0ba474eedabbe5a0ed4952e67a00f5c01551`), `audio/world/gas.wav` (115244 Bytes, Git `cc6cdb2f9a7acda5a0ce37cdac5a329cc3c8368c`). Der genaue Fieldbook-Inventarvertrag, Build-Git-Manifest-Guard, unabhängige Verifier-Runtimehash-Prüfung und Starter-Datei-Preflight verlangen beide konkrete Originale; keine zusätzliche generierte Datei oder Modellzählung. Bestehende private Sprache-/Audio-/Save-/V15-Rollenpfade und Legacy-Inventar unverändert. Quelle/Notice in `assets/audio/world/CREDITS.md`; Native-Hörnachweis separat E250. Kein Build/Staging/Start ausgeführt.


### Explizites CompactExtendedHdNetworkV16-Netzpaket (E249/E271, Quellstand)

`CompactExtendedHdNetworkV16` ist ein eigener, **nur beim Paketbau explizit gewählter Host/Gast-Kandidat zu Fuß** mit derselben Original-Homebase, derselben eingefrorenen HD-Baumbank und tatsächlicher aktueller physischer Szenen-/Netz-Quarantäne. Er verwendet den neuen kompakten HD-V16-Netzowner, nicht die alte V12-/V15-/Nicht-HD-Route. Die ursprünglichen acht Kandidatenauswahlen bleiben unverändert. Kein Produktstandardwechsel, keine Solo-, Fahrzeug-/Industry-/Storage-Power-/bezahlte Stations-/Jetpack-/Sandbox-Funktion für dieses Profil. Auf dem vorgesehenen Abnahmerechner, **nicht ausgeführt**:

```powershell
pwsh -NoProfile -File tools/studio/build/Build-ForestCandidate.ps1 -Profile CompactExtendedHdNetworkV16 -SourceCommit <full-commit> -OutputDirectory <separate-candidate-directory> -TargetDirectory <existing-target-cache> -Jobs 2
```

Das echte Compile-Ziel bleibt dieselbe bestehende native Waldplanet-Example. Vor dem bestehenden Staging-/Buildpfad verlangt der separate Quellguard exakt die tatsächlichen HD-V16-Fresh-/Host-Resume-/Gast-Fabriken, den ausgewählten privaten Host-Slot und das eigene `FRGLBCHD`-Checkpointformat, die notwendige aktuelle Native-Activation, echte Guest-Bootstrap-/Peer-Support-/Original-Homebase-Quelle sowie die immutabel gebundene HD-V16-Identität. Diese reinen Quellpräsenzprüfungen sind **kein Compile- oder Spielbeleg**.

Descriptor und Manifest müssen für das ausgewählte Profil exakt dieselbe versiegelte Network-Capability deklarieren: `hd_network_v16=true`, `guest_equipment=V10` (14 tatsächliche konfigurierte Werkzeuge), `host_fleet_v6=false`, `industry=false`, `host_checkpoint_extension=forest-globe-compact-extended-host-hd-v16-checkpoint`. V10 ist verpflichtend; `None`/`V9` sind hier keine Alternativen. Beim Paketbau optional bleiben nur die bestehenden Host-Ansichten V11/V13 (`-NoHostBreathV11`, `-NoHostToolsV13`), jeweils gemeinsam im Paket festgelegt. Der später separat versiegelte, beim Start explizit wählbare HD-Bewegungsnachweis ist unten beschrieben; Standard bleibt near-only. V15-Topologie und andere Profile dürfen keinen V16-Selektionseintrag tragen. Das Starten entfernt ausschließlich geerbte `FOREST_*` im Kindprozess. Es setzt die echte Auswahl `FOREST_FIELDBOOK_HD_NETWORK_V16=1`, `FOREST_FIELDBOOK_NORMAL_WORLD=1`, `FOREST_OWNER_TREE_BANK=1`, `FOREST_FIELDBOOK_COMPACT_EXTENDED_NETWORK=1`, echtes Extended-Feldbuch, Configured Heat und Guest-V10. Station/Station-Compact/Industry/Storage/Fleet/Direct-Compact/Jetpack/V15/Sandbox sind ausgeschaltet oder nicht gesetzt. Bestehende optionale reine Grafik- und lokale Sprach-/Audio-Präferenzpfade bleiben unverändert.

Nur der tatsächliche Host besitzt einen privaten Speicherplatz im bestehenden paket-ID-isolierten Home-Unterordner: `FOREST_BOOK_COMPACT_HD_V16_HOST_SLOT=host.forest-globe-compact-extended-host-hd-v16-checkpoint`. Die obere `checkpoint_extension` ist dieses exakte Format. Kein Solo-Slot, kein Zugriff auf den historischen Compact-/V15-/Station-Slot, kein Gast-Saveowner; `-ContinueRole solo` wird abgelehnt. Keine Migration und keine alte Slot-Suche. Für Continue und Rejoin dieselbe verifizierte Paket-ID aufbewahren. LocalOnly bleibt Standard; explizite Trusted-LAN-Hostadresse und private Einladungsdatei erfolgen über den bisherigen exakten RFC1918-Pfad. Keine neue Portfreigabe, Interface-Suche oder öffentliche IP. Der Starter schreibt weder Spielstand noch Token; das echte Feldbuch stellt die Einladung erst nach der aktuellen, tatsächlichen Host-Szenenfreigabe aus.

Der gemeinsame bestehende `--fieldbook --weather --owner-trees`-Inventarvertrag wird ohne zusätzliche Kopie verwendet. Der neue explizite `--release-contract hd-network-v16` verlangt die **54** echten Baum-Aliaspayloads (13 Familien × 3 GLB-LODs + 15 exakte Texturen) aus dem unveränderten Git-Pin `0f0f728d541ad001b0a14cc68d0cc58eb628e73f`, ohne historische Ersatzbäume; zusätzlich genau **einen** aus der eingefrorenen Native-Quelle gelesenen Original-Base-Pin `forest/claude/infrastructure/base/models/homebase_lod0.glb` (statt der 20 Station/Fleet-Pins oder 0 Nicht-HD-Pins). Der Git-/Source-/Runtime-/GLB-URI-/Notice-Verifier prüft weiterhin die vollständige gemeinsame Assetinventar-Closure einschließlich der 93 unveränderten übrigen Naturmodelle, des gemeinsamen UI-/Tool-/Audio-/Wetterbestands und der unverändert mitgestagten, aber für V16 nicht aktiven Fleet-/Industry-/Jetpack-Originale. Kein neues Originalasset, kein zweiter Assetbestand. Der unabhängige Offline-Paketprüfer verlangt zusätzlich alle exakten V16-Aliasnamen, SRC→Runtime-Mappings und Git-Pin-Revisionszeilen, verbietet die alten 39 Baum-GLBs und zusätzliche gepinnte Aliase und bindet den einzelnen Base-Pin an den tatsächlichen Asset-/Paket-Hash. Der Starter prüft vorab Original-HD-Marker, gepinnte Baumrevision und die reguläre Original-Base-Datei; weder dieser Pfad noch der Offline-Hashcheck ersetzen die tatsächliche Native-Gate-Prüfung.

**Noch kein Build/Paket/Staging/Start/Test** auf Jans Rechner durchgeführt. E250/E271 müssen auf dem vorgesehenen Referenzrechner nachweisen: echtes frisches Host/Gast-Startup/Continue/Rejoin, tatsächliche passgenaue Original-Base/HD-Baumkontakte in beiden Ansichten, fehlende/langsame/revokierte aktuelle Originale ohne falsche Freigabe, inkompatible alte Tickets/Slots, echte V10-Tool-/m²-/Wallet-/Configured-Heat-Ergebnisse mit optional V11/V13, lokale Einladungsisolation, Input/Bild/Ton/Performance. `release_approved=false` bleibt unverändert; dies ist keine Freigabe für Release oder den künftigen vollständigen HD-Industrie-Koop.


### Explizites CompactCombinedStationJetpackTracksHd-Solo-Paket (E268/E271, Quellstand)

Das neue separate `CompactCombinedStationJetpackTracksHd`-Profil wählt ausschliesslich die tatsächlich bereits integrierte kompakte HD Normal+Station+Industry+Storage+Configured Heat+Jetpack-Solo-Route mit dem originalen, physisch gebundenen Robotersupport. Kein Netzwerk-/Gast-/Solo-altes-Slot-/Altprodukt-Fallback. Alle bisherigen Kandidaten, insbesondere `CompactCombinedStationJetpackHd`, behalten ihre ursprüngliche Auswahl und Identität. Das neue Profil verlangt im Child-Environment zusätzlich `FOREST_FIELDBOOK_ROBOT_TRACKS=1`, setzt die bestehenden tatsächlich erforderlichen V7/Combined/Compact/HD-Flags und nutzt **nur** `FOREST_BOOK_COMPACT_JETPACK_TRACKS_SOLO_SLOT=world-tracks.forest-globe-compact-extended-checkpoint` im eigenen privaten Paket-ID-Verzeichnis. Das kompakte Codecformat bleibt gleich, aber der Frozen-Owner-Profile-Digest des ausgewählten Track-Supports ist neu. Keine stille V7-Migration, kein Lesen/Überschreiben eines alten Slots; die Laufzeit prüft die tatsächliche Identität und unveränderte Originalquelle auch beim Resume und Save.

Vorgesehener Bau ausschliesslich auf dem freigegebenen Referenzrechner mit vorhandenem Target-Cache, **nicht ausgeführt**:

```powershell
pwsh -NoProfile -File tools/studio/build/Build-ForestCandidate.ps1 -Profile CompactCombinedStationJetpackTracksHd -SourceCommit <full-commit> -OutputDirectory <separate-candidate-directory> -TargetDirectory <existing-target-cache> -Jobs 2
```

Descriptor und Manifest müssen das bestehende V7-`jetpack`-Schema 7 mit dem neuen privaten Slot und separat exakt `robot_tracks={recipe:forest-original-tracked-robot-support-v1,local_only:true,slot_key:FOREST_BOOK_COMPACT_JETPACK_TRACKS_SOLO_SLOT}` binden. Die neue Capability ist bei sämtlichen anderen Profilen unzulässig. Der vor Staging/Build bei exakt sauberem Source-HEAD geprüfte Quellguard verlangt die echte `VerifiedRobotTrackSource`-/`with_robot_tracks_selected`-Ownerbindung, tatsächliche Native-Installation, aktuelle Originalimport-/Supportprofil-Prüfung in Vorbereitung/Restore/Save und die ausgewählten realen Frost-Spawn-/Traverse-Callbacks. Keine zusätzliche Spiel-/Renderer-/Physikautorität und kein umgedeuteter Flat-Support. Quellpräsenz ist weder Compiler- noch Native-Beleg.

Der gemeinsame bestehende `--fieldbook --weather --owner-trees`-Inventarvertrag bleibt unverändert. Der separate `--release-contract normal-station-hd-tracks` verlangt die bereits üblichen exakten 20 Base-/Station-/Fleet-Modellpins und 54 HD-Baumaliase; zusätzlich werden unter `immutable_original_robot_track_pins` genau die zwei tatsächlichen Original-Git-Pins aus `src/forest_planet/robot_contact_plane.rs` geprüft, ohne zusätzliche Modellkopie:

- `models/bots/kleiner_roboter.glb`: Git `2440b49d7d1b54fe91de3132a4932815370da08c`, 400220 Bytes.
- `models/bots/grosser_roboter.glb`: Git `92c2cc141dbf3ed9044ab0d28629a0344645f0f7`, 588820 Bytes.

Die übrige 19-Payload-Industrieclosure, Originaltrims, bestehende Jetpack-/Tool-/Fahrzeug-/Wetter-/Audio-/Lizenzbelege und die tatsächliche versionierte Balancing-Datei bleiben dieselben Quellen und werden im gemeinsamen exakten Inventarvertrag geprüft. Der Offline-Verifier fordert beide individuellen Original-Pin-Reihen, die exakten Paketpfade/Hashes/Bytes und die gleiche neue Capability (und lehnt diese Zusatzreihe bei älteren Profilen ab); der Starter prüft die zwei regulären Originalmodell-Dateien mit exakt gemessenen Bytezahlen, der Native-Owner prüft tatsächliche Dateibytes und gemessene Originalgeometrie/Shoe-Rigidität. Kein Austausch oder Kopieren der Originalassets, keine neue Unterhaltung/Simulation. Die echten Pflichten zu Flächen-/Boden-/Raupenfit, Frost-Neigung/Relief, Rand-/Route-/Bewegungs-/Wärmereceipts und wirtschaftlichem Verhalten, Save/Continue/Profil-Isolation und tatsächlichen Bild-/Ton-/Performance-Nachweisen verbleiben E268/E250/E271. **Kein Build/Staging/Paket/Start/Test** ausgeführt, keine Produktstandard-Umschaltung oder Release-Freigabe.


### Optionaler unabhängiger HD-V16-Bewegungskandidat (E249/E271)

Neu gebautes `CompactExtendedHdNetworkV16` bindet **nur** die unterstützte optionale Fähigkeit `network.hd_remote_movement_supported=true` als echten Boolean in Descriptor und Manifest. Der bei gepinntem Clean-HEAD ausgeführte Quellguard verlangt die tatsächlichen Native-/Owner-/Peer-Sweeps, Vorbereitung der aktuellen authentifizierten Originalbaumgeometrie, die separate Near-Optics-Sperre aus `3a1e035a` sowie die Verbindungslokale echte Spawn-Ablehnung aus `ba3466d9`. Kein behaupteter Native-/Zwei-PC-/GPU-PASS. Der Offline-Verifier und Starter verlangen bei vorhandener Fähigkeitszeile die exakte gleichlautende V16-Selektion und beide echten Booleans `true`. Der frühere ansonsten exakte V16-Descriptor ohne diese Zeile bleibt als **near-only** kompatibel; er darf den neuen Schalter nicht verwenden. Alle Nicht-V16-Kandidaten lehnen den Schalter und den Descriptor-Eintrag ab.

Der Starter aktiviert den tatsächlichen bestehenden `FOREST_FIELDBOOK_HD_REMOTE_MOVEMENT=1` **ausschliesslich** bei explizitem `-HdRemoteMovement` auf dem obigen versiegelten V16-Paket. Geerbte `FOREST_*` bleiben wie bisher aus dem Kindprozess entfernt; ohne Schalter ist diese Fähigkeit auch bei neuem Paket aus. Kein neuer Build-Default, Profil-/Asset-/Slot-/Save-Wechsel, kein zusätzliches Netzwerk, keine Migration. Für einen vorgesehenen gemeinsamen Referenzlauf mit derselben verifizierten Paket-ID (nicht ausgeführt):

```powershell
# Host, explizite eigene private RFC1918-Adresse:
powershell.exe -NoProfile -File .\Start-ForestCandidate.ps1 -NetworkScope trusted-lan -HostIPv4 <actual-private-IPv4> -HdRemoteMovement
# Gast, dieselbe Paket-ID und Einladung:
powershell.exe -NoProfile -File .\Start-ForestCandidate.ps1 -NetworkScope trusted-lan -HdRemoteMovement
```

Der Host ist die echte alleinige Bewegungsautorität. Die explizite Option erlaubt den vorhandenen aktuellen authentifizierten und begrenzten Original-HD-Remote-Bewegungspfad auch ausserhalb der bisherigen 10-m-Nahregion; unklare/veraltete/fehlende Kontaktquelle hält nur den betroffenen Gast. Gast-Bezahlen, Gast-Werkzeugkauf, Gast-Hit/Wärme und sicherer Gast-Spawn/Rejoin bleiben durch die vorhandenen getrennten echten lokalen Near-Optics-/Spawn-Nachweise beschränkt. Keine Fernwärme-/Fernshop-/Fernspawn-Freigabe. Der private Host-Slot und seine eingefrorene Identität bleiben exakt `FOREST_BOOK_COMPACT_HD_V16_HOST_SLOT=host.forest-globe-compact-extended-host-hd-v16-checkpoint`. Option ohne bzw. mit Schalter benötigt deshalb **keine** neue Slotwahl; der Starter liest/schreibt keinen Spielstand. Die echten verzögerten/fehlenden Quellen, reguläre unbestätigte Spawn-Ablehnung ohne Host-Fault, Rückkehr zur Nahaktion und Zwei-PC-/Save-/Rejoin-/Bild-/Ton-/Performance-Nachweise sind ausdrücklich offen. Kein Build, Start, Paketerstellung, Verifizierungslauf, Socket oder Test ausgeführt.

### Explizites CompactExtendedHdCombinedV17-Netzwerkpaket (E249/E271, Quellstand)

Der neue Kandidat `CompactExtendedHdCombinedV17` ist **Host/Gast-only**
mit der tatsächlich ausgewählten eigenstandigen kombinierten HD-Identitat,
Originalstation, Industrie, Speicher, Host-Fleet, Jetpack-Originalquelle
und originalem Track-Profil. Der Build verlangt die echten V17 nativen
Start-/Continue-/Join-Fabriken, das tatsächliche aktuelle Composite aus
Station, Industry, originalem HD-Body/Bank und lokalen Besitz-/Source-Gates,
die getrennte Host-/Gast-Aktivierungsquarantane, die echten ACK/Grant/
Revoke-Pfade und Live-Checkpoint-Witness. Die Quellprüfung ist kein
Compiler-, Native-, visueller oder Zwei-PC-Beleg.

Descriptor und Manifest fordern die gleichen konkreten Netzwerkkeys:
`hd_combined_v17=true`, `station=true`, `storage_power=true`,
`jetpack_source=true`, `robot_track_recipe=forest-original-tracked-robot-support-v1`,
`topology_scope=mandatory-original-static` und
`host_slot_key=FOREST_BOOK_COMPACT_HD_COMBINED_V17_HOST_SLOT`.
V10 konfigurierte Gast-Werkzeuge und HostFleet V6 sind Pflicht; V11/V13
folgen der bisherigen optionalen versiegelten Auswahl. Diese Bezeichnungen
sind eingefrorene Auswahl und Quellnachweis, **keine** Behauptung, dass
unbewiesene dynamische Roboter, Gast-Fahrersitze, Gast-Jetpack oder weit
entfernte Interaktionen freigegeben seien. Kein V15/V16- oder Solo-Descriptor,
kein Generator, keine optionale Fernbewegung.

Der bisherige gemeinsame `normal-station-hd-tracks`-Assetvertrag liefert
20 exakte ursprüngliche Base-/Station-/Fleet-Modellpins, 54 genehmigte
HD-Baumaliase (39 GLBs/15 Texturen), die zwei exakten Originalrobotermodelle
mit Track-Support und sieben Original-Jetpack-Modell-/Katalog-/PCM-Payloads
samt ihren Lizenz-/Quellhinweisen. V17 prüft zusatzlich die sieben geladenen
Jetpack-Originalpins gegen die festen Git-Blob-OIDs und Bytezahlen der
nativen Source-Prüfung in `forest_session_jetpack.rs`; kein Austausch und
keine zweite Assetkopie. Der Offline-Verifier verwendet dieselben
konkreten Originalpfade, Hashes/Bytes und bestehende 19 Industrie-Payloads,
originale Trims/Sounds und Notice-Inventar. Der Starter verlangt dieselbe
eindeutige HD-Quellbank und den versiegelten Original-Assetmanifest-Pfad;
die tatsächliche Laufzeit verifiziert die aktuellen Originale weiterhin.

Der Child-Prozess setzt nur die tatsächlich ausgewählten V17
`FOREST_FIELDBOOK_HD_COMBINED_V17=1`,
`FOREST_FIELDBOOK_NORMAL_WORLD=1`, `FOREST_OWNER_TREE_BANK=1`,
`FOREST_FIELDBOOK_EXTENDED=1`, `FOREST_FIELDBOOK_COMPACT_EXTENDED_NETWORK=1`,
`FOREST_FIELDBOOK_CONFIGURED_HEAT=1`, `FOREST_FIELDBOOK_INDUSTRY=1`,
`FOREST_FIELDBOOK_HOST_FLEET=1`, `FOREST_FIELDBOOK_GUEST_CONFIGURED_V10=1`
und die bestehenden expliziten gewählten Netzwerk-/Wetter-/Anzeigeoptionen.
Die älteren Solo-Station-/Storage-/Jetpack-/Tracks-Selektoren bleiben aus;
die V17 Owner-Identitat enthalt diese Begriffe als neue immutable Auswahl,
nicht als gemischte lokale Altprofile. Keine geerbten FOREST-Variablen.

Der einzige private Spielstands-Slot ist
`FOREST_BOOK_COMPACT_HD_COMBINED_V17_HOST_SLOT=host.forest-globe-compact-extended-host-hd-combined-v17-checkpoint`
im eigenen unverwechselbaren Paket-ID-Verzeichnis. Keine Solo-Slot-Erzeugung
oder -Continue; kein Scan, Import, Migration, Überschreiben oder Fallback aus
anderen Profilen. Gast bleibt ohne lokalen Spielstandseigentümer.

Vorgesehener ausschliesslicher Aufruf auf dem vereinbarten Referenzrechner
mit bestehendem Target-Cache, **nicht ausgeführt**:

```powershell
pwsh -NoProfile -File tools/studio/build/Build-ForestCandidate.ps1 -Profile CompactExtendedHdCombinedV17 -SourceCommit <full-commit> -OutputDirectory <separate-candidate-directory> -TargetDirectory <existing-target-cache> -Jobs 2
```

Dort erst nach erfolgreichem realem Package-Build und Offline-Verifier
mit derselben konkreten Paket-ID Host/Gast-Bootstrap, Originale, F5/Continue,
Recovery, echte aktuelle Topologie-ACK/Grant/Revocation, Tool-/Frost-/Wallet-/
Host-Fleet-/Jetpack-/Industrie-Receipts sowie Bild/Ton/Performance im
gemeinsamen E250 abnehmen. **Kein Build/Staging/Paket/Start/Test** ausgeführt,
kein neues Produkt-Default, keine Release-Freigabe.
