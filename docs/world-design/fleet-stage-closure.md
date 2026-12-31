# V2 Fleet / Station: vollständige lokale Asset-Closure

**Belegstatus:** Asset- und lokale QA-Budgetprüfung bestanden; kein nativer Start-, Physik-, Bild-, Ton-, Koop- oder Release-Nachweis. E250 bleibt offen.

## Tatsächlicher Fehler und Korrektur

Der Medium-V2-Nativlauf des Builds `caf14a85750a1d6624d8ff4d0289ad19a6968577` endete nach 420004 ms mit Exit 1. `native-err.log` unter `autostart-v2-medium-caf14a85-20261231-211711729` nennt 51 konkrete ERROR-Einträge: 46 unterschiedliche ALW-PNG-Pfade, die zwei originalen Fonts Fraunces-Bold/Nunito-Bold und drei Original-WAVs (`village_life/klang/{axt_0,lagerfeuer,schwimmer}.wav`). Die historische 821-Payload-HD-Stage hat diese Dateien nicht. Keinen Deadline-Erfolg daraus ableiten.

Die lokal ausgecheckten älteren Packager-Quellen auf `06e15915` sind nicht mit den ALW-fähigen Packager-Quellen des geprüften Build-Commits identisch. Für die neue Stage wurde **kein älterer Packager**, keine nachträgliche Überlagerung und kein neues Asset verwendet. Die originalen Python-Module `tools/forest_*.py` und der Fleet-Launcher wurden bytegenau aus Git `caf14a85750a1d6624d8ff4d0289ad19a6968577` in ein separates temporäres Werkzeugverzeichnis gelesen. Der offizielle Fleet-Wrapper ergänzte seine bestehenden originalen Modell-/Audio-/Font-Roots; `forest_preview_assets.stage` lief mit `owner_trees=True, fieldbook=True, weather=True, gas_generator=True` gegen genau denselben Git-Baum in einem vollständig neuen Ziel. Anschließend derselbe Wrapper `verify_only=True` und der unabhängige bisherige Originalprüfer:

```text
python -B forest_candidate_assets.py --repo <Git-Repository> --source-commit caf14a85750a1d6624d8ff4d0289ad19a6968577 --manifest <neue Stage>/forest/asset-manifest.json --owner-trees --release-contract normal-station-hd-tracks-gas-generator
```

Das Werkzeug muss aus dem angeführten unveränderten Quellcommit ausgeführt werden. Der vorhandene reguläre `forest_fleet_assets.py --rev <commit> --out <neue Stage> --owner-trees --fieldbook --weather --gas-generator` (anschließend `--verify-only`) ist funktional derselbe Aufruf. Beide historischen Stages wurden weder überschrieben noch um weitere Assets ergänzt; keine Hardlinks zu alten Stages erzeugt.

## Tatsächlicher Nachweis (31.12.2026)

- Stage: `assets-hd-caf14a85-fleet-500k` im lokalen E339-Core-Takeover-Prüfordner; eigener isolierter Root, 984 ausgewählte Nutzdateien, 515783337 Bytes im Originalmanifest. 44 Naturfamilien (13 genehmigte HD-Familien, 31 approved), 132 Natur-LODs. 549 GLBs, 3626 geprüfte externe Referenzen/89 eindeutige Abhängigkeiten nach Packager.
- `FOREST_ASSET_STAGE_OK`, `FOREST_ASSET_VERIFY_OK`. Unabhängiger `forest_candidate_assets.py` Exit 0, `exact_asset_inventory_verified=true`, `ordinary_glb_uri_closure_verified=true`: 930 exakt ausgewählte gewöhnliche Quellzeilen, 510 gewöhnliche GLB-Dateien mit 3449 URI-Kanten/74 eindeutigen Abhängigkeiten und 54 nach ursprünglicher HD-Quellrevision verifizierte Aliaszeilen. Native Build-Quellidentität der 930 gewöhnlichen Manifestzeilen zusätzlich durch vorhandenes `v2_stage_compatibility` gegen den tatsächlichen Build-Commit bestätigt. Originale Station/Fleet/Roboter-Ketten/Generator-Pins und Originalhinweisplan geprüft. Keine Auslieferungs-Lizenzfreigabe; kein separates Hinweisverzeichnis in dieser QA-Stage.
- Alle **51/51 original protokollierten Fehlerpfade** sind im neuen Manifest vorhanden und auf Platte geprüft. 142 ALW PNGs, beide konkret fehlenden Fonts, alle fünf originalen Dorfleben-Klang-WAVs (`axt_0`, `axt_1`, `axt_2`, `lagerfeuer`, `schwimmer`). Keine neuen UI-/Klangdaten erzeugt. Laufzeitinventar vor QA-Budget exakt 985 Dateien (984 Nutzdateien + Manifest), keine konkurrierenden/ungerichteten Dateien.
- Vollständiger maschinenlesbarer Prüfbericht neben dem Stage-Ordner: `verify-hd-caf14a85-fleet.json` SHA256 `cc5b50ad40be11887e2c5ec2f8f9099505681b613fb74b3b50c4b26460e67f9d`.
- Historische HD-Manifest-SHA256 unverändert `67e1fa3d75fc1575ddc6f33c44f89966fc7a62037f2ba747739afd934256a2ae`, historische Full-967-Stage-Manifest-SHA256 `d3584468fd88c80b7b04d31a34e5251cf666ef9c6c9fdd645c948744fd4f4169`.

## Isoliertes QA-Geld und exakte Bindung

Erst nach beiden Originalprüfungen wurde die einzige originale `balancing.toml` mit genau einem Dateilink bytegenau gegen Git geprüft. Original-SHA256 `6888d3a9fd9e7ec9756473ca0fb782bcade6c332c4e48df89c0930e65473d630`. Dieselbe unveränderte Fleet-Launcher-Funktion `budget_bytes` änderte ausschließlich `wirtschaft.startgeld` von 0.01 auf 500000.0; atomarer Ersatz nur im neuen `500k`-Root. Der Marker wurde mit derselben `budget_proof`-Funktion erstellt; in diesem isolierten Prüflauf war ausschließlich die explizite neue Quellrevision statt der historischen V1-Konstante gesetzt. Die vorhandene `check_budget`-Funktion prüfte anschließend das vollständige Manifest, alle unveränderten Nutzdateien, genau eine Balancing-Quelldatei und Marker erfolgreich. Die Original-Manifestbytes bleiben unverändert; dies ist keine Produktionsbalance.

| Datei | Bytes | SHA256 | FNV-1a 64bit |
|---|---:|---|---|
| `forest/asset-manifest.json` | 375949 | `cc0aaa18f0e9db254f141a4080443dc7fa5002b2ecffae121a724bc14fddf7bc` | `94c85a5734d60a6b` |
| `balancing.toml` (QA) | 34510 | `bc0f7ba5dbede28623b1e12b481e2ad3c6cb5a34f1cc1b4a9b12c6edbda512c9` | `d1b0388ad420e41d` |
| `.fleet-500k-preflight.json` | 349 | `019c508d7c94f04535bea76a15945f1b88b20899700b0c12c45a89986e799b51` | `b4a47bb34f60805c` |

Die native private QA-Autorisierung und der Launcher müssen dieses **neue explizite geprüfte Tupel** binden, nicht einen beliebigen Manifestpfad akzeptieren oder die alte 821-Stage als vollständige V2-Stage deklarieren. Historische V1-Läufe bleiben an ihrer bestehenden, getrennten Freigabe. Die nächste neue Build-Revision muss die 930 gewöhnlichen Payload-IDs und 54 expliziten HD-Alias-Pins erneut bestätigen. Die Stage-Prüfung beseitigt die konkret fehlenden Quellen; erst ein tatsächlicher erneuter nativer Medium/Small/Large Start kann zeigen, ob weitere Startup-Probleme bestehen.

## E341: separat geprüfte native Winterwald-Art-Stage (nur lokale QA)

Der folgende **zusätzliche Prüfstand** ist kein Ersatz des oben beschriebenen Hauptpakets. Nach der Art-Übergabe änderte `faa08e4ebec1e8f72ac514c46f0a8de91ffae564` gegenüber `fd6083fe` ausschließlich das ursprüngliche Modell `assets/ui/winterwald.glb` (jetzt 4977952 statt 1827696 Bytes) und seinen Generator `tools/ladeplanet.py`. Nur die neue tatsächliche Originaldatei soll im aktuellen Test laufen; keine alte Variante, keine nachgebaute Miniatur. Die unveränderte native Quelle `src/studio/cozy_menu/loading/planet.rs` lädt exakt `ui/winterwald.glb`, Mesh 0/Primitive 0. Das neue GLB enthält eine Scene, einen Node, ein Mesh/Primitive, 125461 Vertices, 366015 gültige U32-Indizes (122005 Dreiecke), gepackte normalisierte RGBA und einen internen BIN-Buffer (4976968 Bytes); keine externen Abhängigkeiten. Die ursprüngliche Canonical-Paketauswahl kennt diese zusätzliche Quelle bislang nicht. Deren Eigentümer hat eine getrennte Übergabe; kein Eingriff des Kernteams in seine reservierten Packager.

Die lokale QA-Hilfe `tools/world_design/fleet_stage/prepare_winterwald_qa.py` erzeugt daher ausdrücklich **ein einziges neues, privates, versionsgebundenes Testpaket** in einem frischen, nicht überlappenden Root. Sie extrahiert die tatsächlichen unveränderten Packager/Prüfer aus genau `faa08e4e`, führt zuerst die bisherigen originalen Stage/Verify-Only- und unabhängigen Canonical-Generator-HD-Release-Prüfungen aus, konserviert deren Baseline-Manifest und Bericht außerhalb der Runtime und erstellt erst **danach** die einzelne native Test-Asset-Erweiterung. Sie prüft diese neue Gesamtinventarliste unabhängig mit dem bestehenden `forest_evening_package_check.verify_assets` und dem zusätzlichen exakt festgelegten QA-Vertrag: alle ursprünglichen 984 Datensätze unverändert (inkl. Hashes, Pfade, ALW, Originale, 54 Alias-Pins), ausschließlich eine neue Originalzeile mit tatsächlichem Git-Blob, SHA, Bytezahl, Pfad, GLB-Header, interner BIN-/Index-Closure und exakter nativer Quellenreferenz. Die unveränderte alte unabhängige Release-Contract-Prüfroutine muss die neue Zeile weiterhin ausdrücklich ablehnen; die Voll-Stage wird keinesfalls als alter Canonical-Contract ausgegeben. Kein separater Produktions-Paketvertrag erfunden.

Reproduktion nur gegen die unveränderte vollständige Git-Historie; Pfade müssen **neu** sein, nicht die vorhandenen Nachweis-Stages:

```text
python -B tools/world_design/fleet_stage/prepare_winterwald_qa.py --repo <Git-Repository> --out <neue-isolierte-art-500k-Stage> --evidence-dir <neuer-Nachweisordner-außerhalb-der-Stage>
```

Tatsächlicher Lauf am 31.12.2026: Exit 0; `assets-hd-faa08e4e-art-qa-fleet-500k` im lokalen E339-Core-Takeover-Prüfordner. Canonical-Baseline 984 Nutzdateien, 515783337 Bytes, unabhängiger Original-Contract (930 gewöhnliche Quellzeilen, 510 gewöhnliche GLBs, 3449 URI-Kanten/74 eindeutige Abhängigkeiten, 54 ursprüngliche HD-Aliasse) vollständig bestanden. Vollständige isolierte Art-Testinventarliste **985** Original-Nutzdateien, **520761289** Bytes, **931** gewöhnliche Git-Zeilen und 54 ursprüngliche HD-Aliasse; alle tatsächlich durch den unabhängigen Original-Byte-/Git-/Pfad-Prüfer verifiziert. Nach unveränderter originaler QA-Geld-Funktion genau **987** tatsächliche Dateien (985 plus Manifest und QA-Marker); 500000.0 Startgeld, keine Produktionsbalance. Zwölf ausdrückliche Negativprüfungen grün: fehlende/extra Zeile, fremde Revision, fremde Blob-ID, falscher Alias, veränderte Baseline-Zeile, falsche Release-Behauptung, fehlender/extra Inventarpfad, defekter GLB-Header, veränderte GLB-Binärdaten, externer GLB-URI. Die alte Canonical-Release-Prüfung verweigerte exakt `extra=['assets/ui/winterwald.glb']`, wie für diesen ausschließlich lokalen Art-Teststand vorgesehen.

Originalbelege unter `fleet-art-qa-proof-faa08e4e`: `canonical-baseline-manifest.json`, `canonical-baseline-report.json`, `native-art-qa-report.json` (SHA256 `3e4e5959081670f8db763cc390867b823034c25979f4b8369e846be605f3ed7f`). Zusätzlich sind die exakt aus Git ausgelesenen Prüfmodule erhalten. Vorherige caf14a85-Manifest-SHA256 unverändert `cc0aaa18f0e9db254f141a4080443dc7fa5002b2ecffae121a724bc14fddf7bc`; weder alte Stage noch Nachweise verändert. Nur eine neue Stage; keine zweite vollständige Baseline-Kopie.

| Datei | Bytes | SHA256 | FNV-1a 64bit |
|---|---:|---|---|
| ursprüngliches Canonical-Baseline-Manifest (außerhalb Runtime) | 375949 | `1cbff060144c71e3000fc0b2c388432e7ae859de6714e585cf9c4b521f115874` | `f66ebd6d3dabfd06` |
| `ui/winterwald.glb`, Git-Blob `b5304e4cbd055ae51a692171eff5e49163b06a84` | 4977952 | `e1ab9ff7affd13980a50860f1992be548d7cd258df79ffa78721f55dc8855c57` | `fa3f3d9c5a0215a1` |
| `forest/asset-manifest.json` (erweiterte native QA, kein alter Canonical-Contract) | 376419 | `5f508dbaa7b67406a9edfcc25f50f3ce0a15930e51d7437d174b902cd2bcad41` | `566a34c8b03fcc6c` |
| `balancing.toml` (QA) | 34510 | `bc0f7ba5dbede28623b1e12b481e2ad3c6cb5a34f1cc1b4a9b12c6edbda512c9` | `d1b0388ad420e41d` |
| `.fleet-500k-preflight.json` | 349 | `40fc0f2b504fa157016c646239e28ecd7b9a8a060023b32e215f55e27a7f270a` | `71a41e2dd9fde5c6` |

Die vollständige Art-Test-Manifest-Metadatenzeile lautet `native_qa_extension: { profile: "local-native-winterwald-qa-only/1", canonical_base_rows: 984, canonical_release_approved: false, added_original_source: "assets/ui/winterwald.glb" }`; `source_commit` identifiziert immer den neuesten oben nachgewiesenen Original-Artcommit. Die explizite neue QA-Launcher-/Native-Freigabe muss das neue Tupel und sämtliche Zeilen sowie den Original-GLB messen; keine Aufweichung der zwei historischen/test-only Profile. Kein nativer/GPU-Lauf durchgeführt, keine tatsächliche Ladebildschirm-/Spiel-/Koop-/Audio-/Performance-/Release-Freigabe. Die reguläre Produktverpackung des neuen Original-GLB bleibt beim bisherigen Packager-Eigentümer offen.
