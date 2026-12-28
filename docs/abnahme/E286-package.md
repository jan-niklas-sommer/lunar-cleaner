# E286 – dauerhaftes natives Asset-Testfeld: Paket und Start

- **Gebauter exakter Main-Stand:** `e01d8a000d7f012edb1752643076778faeb22bd6`, isolierter sauberer Worktree `E:/lc-e286-package`.
- **Eigenstaendiger Einstieg:** `forest_asset_testfield`, kein Produktionsplanetenmodus und kein alter Spielstand. Geordnete Entwicklungsflaeche.
- **Build:** `cargo build --locked --offline --example forest_asset_testfield -j1` mit vorhandenem E-Cache, Debug-Info 0, Inkremental aus. Exit 0, optimiertes dev-Profil, 50,92 s, 12 nichtblockierende Warnungen. Neu erzeugte EXE UTC 2026-12-28T22:07:39.0309078Z (Kopie hashgleich), 241215480 Bytes.
- **EXE SHA256:** `DC3E07401AD58DBA806806757B6DB1AB6861C46CD0A69A2EA8F196E3952EC98C`.

## Isolierte Assets

Das bereits gepruefte Asset-Paket stammt aus `69bd575aa4a231e35d12ec08abc1640f1e6a7be3`, bewusst getrennt vom Build-Commit. Seine 661 Manifest-Eintraege (370706195 Bytes; 662 physische Dateien inklusive Manifest) wurden in genau eine neue versionsgebundene Testfeld-Ausgabe kopiert. Alle Eintraege einzeln SHA256- und Groessen-geprueft, exakt keine fehlenden/weiteren Dateien; gepruefter Manifest-SHA256 `CD1E626C665D8C31D22C293029831632B51253F32C44A52624B465D4E5609E4F`. Die generische aktuelle Asset-Verify-Auswahl meldet 635 Pfade fuer ihre aktuelle Auswahl, die zusaetzliche vollstaendige Manifestpruefung belegt explizit alle 661, auch die zusaetzlichen bereits abgenommenen Modell-/Audioeintraege. Kein Aliaswechsel oder Restaging.

`tools/forest_testfield_catalog.py` aus `f488ccca` (identischer Git-Blob auf Main `0aff926a`) lieferte aus genau dieser Stufe **129 eindeutige Eintraege, 29 Frost-Paare, 44 freigegebene Vegetationsfamilien, 25 Zonen**, Bestand von Haus-/Homebase-/Hangar-, Robotik-, Fahrzeug-, Werkzeug-, Figuren-/Hand-, Tier- und Naturassets inkl. See. JSON/TOML exakt identischer Roundtrip. Der native Einstieg liest TOML; JSON bleibt auditierbarer Beleg.

- JSON SHA256 `527EF450D3FEAFA71F8C388899164F73738E3F838E7FD8B710FA62CB1BD9AD1F`
- TOML SHA256 `1E95256D07D1BE7D2DC8EA41CC3BD19EF7CE09CB7577881C0CD4F8A3B353B15C`

## Permanente Startdatei (Windows)

- Versionspaket: `E:/lunar-cleaner-playtests/Asset-Testfeld/20261228-29db3667/`
- `forest_asset_testfield.exe`, `runtime-assets/`, `testfield-catalog.json`, `testfield-catalog.toml`, `Asset-Testfeld-Start.cmd` liegen gemeinsam dort.
- Stabile Startdatei: `E:/lunar-cleaner-playtests/Asset-Testfeld/Asset-Testfeld-Start.cmd` verweist auf die aktuelle Version.
- Desktop `Asset-Testfeld.lnk` tatsaechlich angelegt und ueber WScript erneut gelesen; Ziel und Arbeitsverzeichnis stimmen exakt mit stabiler Startdatei ueberein. Kein vorhandenes Shortcut ueberschrieben.
- Launcher setzt den separaten Asset- und Katalogpfad; alte Sandbox-, Save- und Proof-Umgebungsvariablen geloescht. Keine Startargumente, keine Save-Geschaeftslogik, kein alter Spielstand kopiert oder angefasst.
- Konkrete Belege im Versionspaket: `asset-all-manifest-verify.log`, `asset-verify.log`, `catalog-verify.log`, `build.log`, `package-proof.json` (Hashes, Pfade, Buildstand und Zeit).

**Restnachweis:** Der Paketbau belegt vorhandene exakt kompilierte ausfuehrbare Datei und voneinander isolierte Ausgabe, nicht die sichtbare native Vollstaendigkeit oder Schneeaesthetik. Root fuehrt den einmaligen sichtbaren Start und die native Reihen-/Frost-/See-/Reset-Abnahme durch. Kein paralleler GPU-Lauf und kein zweiter produktiver Spielmodus aus diesem Paketauftrag.

**Native Startbeobachtung Root (28.12.2026):** Genau dieses Paket wurde sichtbar gestartet, PID 43184 reagierte. Laufzeitprotokoll: 129 Basisassets, 158 Szenenwurzeln, 25 Zonen; alle 44 Vegetations-Schneekappen geladen, Homebase-/Katzenanimation bereit, kein beobachteter fataler Assetfehler. Desktop-Verknuepfung ebenfalls verifiziert. Das belegt den tatsaechlichen nativen Start und die Ladefrontier; die konkrete visuelle Detailpruefung von Schmelzverlauf, See und wiederholtem Reset bleibt eigener Nachweis. Keine weitere Instanz aus dem Paketauftrag gestartet.
