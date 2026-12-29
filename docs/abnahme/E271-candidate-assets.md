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
