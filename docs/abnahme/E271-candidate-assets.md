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
