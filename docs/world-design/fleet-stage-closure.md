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
