# E244 – Provenienz der vom Owner freigegebenen Natur-GLBs

## Befund: BLOCKER, nicht fehlende Assets

Owner wählte die in der Nacht erstellten 44 Originalmodelle aus `art/vegetation/`, ausdrücklich nicht Claudes nachbearbeitete Modelle. Der definitive Review ist `art/vegetation/review/human-approval.json` (ba87e674), `reviewed_gallery_source_commit=ee089a17a467870c480bbabc21356eef60918172`. Für jede Familie ist die Freigabe an `SHA256(SHA256(LOD0)||SHA256(LOD1)||SHA256(LOD2))` als verkettete hexadezimale SHA-256-Strings gebunden (entspricht `gallery_build.py`). Die neun Groundcover-Review-IDs ohne `models/` werden ausdrücklich auf den tatsächlichen Pfad `groundcover/models/` abgebildet. Keine Freigabe anhand von Dateinamen oder ästhetischer Ähnlichkeit.

Audit-Ziel `3aeedbb3e1888330a4000c83c52d5cdd3cc92eb7`: **44/44 Owner-Freigabeketten und 132/132 originale Git-GLB-Bytes stimmen exakt mit dem Review-Commit überein**; lokale und globale Rust-Auswahlkataloge entsprechen exakt denselben 44 Familien. Der parallele `art/claude-cozy/nature/`-Pool enthält ebenfalls 44 Familien × 3 LODs, aber **0/132 Byte-Übereinstimmungen** mit dem freigegebenen Original. Zweiter älterer Claude-Pool `art/claude-cozy/vegetation/`: 15 Familien / 45 GLBs, bereits durch den bisherigen Stager ausgeschlossen. Beispiele (echte SHA-256 aus Git-Bytes):

| Familie, LOD0 | Owner-Original | Claude-Variante |
|---|---|---|
| trees/birch_a | 579b7b61780ef9ca43b6c99c6404a39215e253bb157176da5ea7af57301dcde1 | 68f7a72336415c5f49c511a484948baf1ab76b3752e0059b49e2a1ecfa51ef46 |
| conifers/pine_a | 301860328a0ab71fd147a96bd22d16e4b67c656a2d284abd8cba730ab38281e4 | 862d12e94ab9d1b0be0a85f2dee18d35aaf8b24deb9d2174e4375aa423c165e0 |
| groundcover/models/grass_a | 5086340ece510aacea584943eeb560c3d7a8a6b51447a8b39704a4de924ddc15 | de2f0b72448bb78b048e063d06a6aa201b5d8dcaa7536d8d0b588055d739fa5c |

## Tatsächliche Preview-/Fleet-Staging-Bytes

Lesend beide vorhandenen Pakete geprüft, ohne ihnen ein neueres Git-Label zu geben:

| Paket | Tatsächlicher `source_commit` | Owner-Originale | Claude-Variante | Tatsächliche Datei-/Git-/Manifest-Übereinstimmung |
|---|---|---:|---:|---:|
| `runtime-assets-showcase-4e008803` (Fleet, 15 Waldflotte-GLBs) | 4e00880350520079a064dedb58fabe10605ccf3e | 132 | 132 | 264/264 |
| `runtime-assets-beta-4815edf4` (Preview ohne Fleet) | 4815edf42e73e6f8dd1707165599e37b25fdbb03 | 132 | 132 | 264/264 |

Alle **528 tatsächlichen Laufzeitdateien** sind v2-GLBs mit korrektem Header/Dateilänge, stimmen exakt mit ihrem jeweils im tatsächlichen Staging-Commit dokumentierten Git-Blob und SHA-256 überein; beide Banken sind zudem byteidentisch mit dem entsprechenden aktuellen Quellpool. Beide Manifeste melden `nature_sources={approved:44,claude:0}` und enthalten 44 ordentliche Katalogeinträge zur Owner-Bank. Das ist jedoch nur deren separate Katalogstatistik, kein Laufzeit-Auswahlnachweis. Die drei tatsächlichen Loader wählen in beiden Staging-Commits `forest/claude/nature/` und damit global 0/132, lokal 0/132 und im alten direkten Kugelprototyp (9 Familien) 0/27 freigegebene LOD-Bytes. Falsch ausgewählte Variante ist keine beschädigte Datei.

## Gezielte Folgemaßnahmen (separat reservieren)

- `src/forest_planet/global_decor_render.rs:120` und `src/forest_planet/preview_nature_lod.rs:78`: kanonischen Owner-Laufzeitpfad `forest/nature/...` verwenden; keine Modellduplikation/Umbenennung oder unbewiesene Aliasannahme.
- `examples/forest_planet_global_play.rs:1239`: auch alten direkten Vegetationsloader auf Owner-Pfad umstellen, sofern nicht entfernt; die bereits vorhandenen stabilen E244-IDs erhalten.
- `src/forest_planet/preview_local_frost.rs:335` Kontakt-Classifier `contact_asset` auf kanonischen Owner-Präfix umstellen; Testfälle 1322/1330/1338 korrigieren, alte Aliasfamilie nicht als aktiven Spielpfad akzeptieren. E245-/Frost-/Cap-Evidenz mit tatsächlichem Owner-GLB erneut prüfen. `preview_layout.rs:821` dokumentiert aus Claudes Geometrie abgeleitete Eiszapfen-Anker; vor visueller Abnahme mit der tatsächlichen Owner-Baumkronengeometrie vergleichen/neu binden (kein blindes Übertragen alter Ankerwerte). Prüfen: Schneecaps tatsächliche Oberfläche, Ground-Anker, beide LOD-Übergänge, Clipping und Spielerblickfeld.
- `tools/forest_preview_assets.py:109`: beide nicht freigegebenen Präfixe `art/claude-cozy/nature/` und `art/claude-cozy/vegetation/` explizit ausschließen; `nature_family_report` darf nicht wieder die falsche Teilstatistik als Beweis der Laufzeitwahl melden. Fleet delegiert die Basis (`forest_fleet_assets.py`), mit Doti koordinieren. Ein frisches Staging je tatsächlichem Source-Commit, keine vermischten alten Dateien; bestehende Playtest-Verzeichnisse nicht überschreiben.
- `examples/forest_global_decor_cpu.rs:296–297` prüft bisher absichtlich beide Pools; auf Owner-GLBs plus Ausschluss der konkurrierenden Bank umstellen. Global-Decor-Tests 1093/1098 erwarten den alten Alias; korrigieren. Studio-Referenzen `tools/studio/material_audit/{audit.py,global_trace.py,nature_route.py,runtime.py,test_nature_route.py,test_runtime.py}` mit Doti abstimmen, da diese bewusst alte Claude-Materialdaten prüfen. `tools/forest_evening_package_check.py:133` ist eine generische Manifest-Zuordnung und kein Laufzeit-Auswahlbeweis. Historische Abnahmen E244/E245/E259 sind als historische Claude-Evidenz zu kennzeichnen, nicht auf Owner-Version übertragen.
- Erst nach korrigierten Loadern, exakt neuer Paketprovenienz und nativer Sichtprüfung neues Spiel als freigegebene Natur bezeichnen. Die 132 freigegebenen Originale bleiben unverändert; keine von Claude/Studio/anderen Teams bearbeiteten Assets anfassen.

## Reproduzierbarer Fail-Closed-Test

`python tools/test_forest_approved_nature.py --self-test` → 3/3 bestanden (Freigabekette/Reihenfolge, Pfadregeleindeutigkeit/Packager-Filter, unsicherer Pfad/JSON-Duplikat). Tatsächlicher Audit:

```powershell
python tools/test_forest_approved_nature.py --rev 3aeedbb3 --stage C:\dev\lc-e247-next\runtime-assets-showcase-4e008803 --stage C:\dev\lc-e247-next\runtime-assets-beta-4815edf4
```

Exitcode **1**, 15 Befunde (5 Quellpfad-/Filterfehler und je 5 historische Paketabweichungen), beabsichtigt als blockierende Regression. Git-Blob-Binärauflösung, daraus berechnete SHA-256 und vollständige Staging-Dateibytes sind unabhängige Prüfschritte, nicht bloß Manifest-Stringvergleich. Nach Korrektur neu gestagte Preview/Fleet-Dateien einzeln mit `--rev <exakter Staging-Commit> --stage <neues Paket>` prüfen: genau 132 aktuelle genehmigte Original-GLBs, keine konkurrierende Claude-Bank/Datei, alle tatsächlichen aktiven Präfixe `forest/nature`, Classifier passend und Exitcode 0. `--stage` wiederholbar; fremde/ältere Paket-Commits fallen absichtlich durch. Keine Paketerstellung, kein GPU-Lauf, keine visuelle Freigabe behauptet.

## Unabhängige Nachprüfung des Korrektur-Feature-Branches

`python tools/test_forest_approved_nature.py --rev 7c7ffabe --stage E:\lc-stage-approved-nature-fix-5f482755`: Der tatsächliche neue Paket-Commit ist `7c7ffabe5ecf891cb3a51937dd245189f0122a24` (Ordnername ist kein Source-Commit). 44/44 Owner-Ketten, **132/132 tatsächliche freigegebene GLBs bytegenau bestätigt, 0 konkurrierende Claude-Dateien**, `forest/nature` local/global jeweils 132/132, beide Packager-Präfixe ausgeschlossen, Frost-Classifier korrekt. Nur zwei erwartete Befunde: der alte direkte 9-Familien-Prototyp liegt in diesem Feature-Branch noch auf dem entfallenen Alias (0/27). Seine separate Korrektur `5928e5ab` ist bereits auf `origin/main` (bei Prüfung `e6165a5a`); sie enthält tatsächlich `forest/nature` als Loader. Agent6-Commit 7c7ffabe war zu diesem Prüfzeitpunkt noch nicht in `origin/main`, daher kombinierte Quelle und frisches kombiniertes Paket noch nicht als Endabnahme behauptet. Auf dem korrigierten Feature-Paket nur diese zwei Legacy-Befunde, keine Quellen-/Staging-Byte-Abweichung.

## Kombinierte Main- und aktuelle Fleet-Pakete: bestanden

Nach Integration der korrigierten globalen, lokalen, direkten Legacy-Pfade und des Packager/Classifier-Guards sind zwei frische **getrennte** Fleet-Pakete auf E: erstellt worden. Kein älterer Stage überschrieben. Das zweite Paket enthält die neueren neun tatsächlichen Fahrzeug-LOD-GLBs (Buschflugzeug, Hovercraft, Unimog; jeweils 0–2) aus Doti-Integration e3a6e410.

| Paket | Exakt gestagter Git-Commit | Dateien | Bytes | Packager Stage / Verify-only | Unabhängiger strikter Gate |
|---|---|---:|---:|---|---|
| `E:\lc-stage-approved-main-64182ea9` | 64182ea998d363216856e9417eb2bfa5d507b490 | 585 | 272254790 | OK / OK | OK, Fehler 0 |
| `E:\lc-stage-approved-main-51eaa38f` | 51eaa38fe7cef2b322e5f59d101b480f3d1a2fab | 585 | 272316441 | OK / OK | OK, Fehler 0 |

Beide Original-Packager-Läufe bestätigen 44 Familien, `approved:44,claude:0`, 132/132 LODs, 3105 externe GLB-Referenzen mit 49 eindeutigen Abhängigkeiten. Unabhängiger Gate bestätigt je Paket tatsächliche on-disk Owner-GLBs 132/132, lokale/globale Auswahl jeweils 132/132, direkter Legacy-Prototyp 27/27. Null Claude-Natur-GLBs im Manifest und auf der Festplatte; alte Alias-Verzeichnisse nicht angelegt. Owner-Freigabeketten und Review-Git-Commit unverändert 44/44, drei aktiven Loader zeigen auf `forest/nature`; beide Ausschlüsse und kanonischer Frost-Classifier erkannt. Die historische Fehlprüfung bleibt daneben absichtlich rot.

Zusatzgate `--fleet` bestätigt in **beiden** neuen Paketen unabhängig 15/15 tatsächliche Fahrzeug-GLBs (fünf Familien × drei LODs), 3/3 vorhandene 48×48-Karten-Status-PNGs (`nav-map`, `nav-homebase`, `ice-snow`), 15/15 explizit erforderliche Fleet-Motor-/Tool-WAVs und die gesamte tatsächlich manifestierte WAV-Bank 34/34 (einschließlich zweier Studio-Ambience-Dateien) per exaktem Git-Blob, SHA-256, Größe und Dateiformat. Keine künstliche WAV-Erzeugung oder Hörtest behauptet. Alle Pakete bleiben für Root-Kandidatenbuilds unverändert erhalten.

Reproduzierbar je Revision, mit **exaktem** Source-Commit (nicht beweglichem Main-Zeiger):

```powershell
python tools/forest_fleet_assets.py --rev 64182ea9 --out E:\lc-stage-approved-main-64182ea9
python tools/forest_fleet_assets.py --rev 64182ea9 --out E:\lc-stage-approved-main-64182ea9 --verify-only
python tools/test_forest_approved_nature.py --rev 64182ea9 --stage E:\lc-stage-approved-main-64182ea9 --fleet
# Analog 51eaa38f, mit E:\lc-stage-approved-main-51eaa38f.
```

Dieser **Quellen-/Dateibyte- und Auswahl-Gate** ist bestanden. Native Sichtqualität, tatsächliche GLB-Instanzierung/LOD-Kontakt, Eiszapfen-Anker der abweichenden Owner-Geometrie, echte GPU-Abnahme sowie Hören des Laufzeitmixes bleiben getrennte Aufgaben. Keine visuelle Abnahme aus Hashgleichheit abgeleitet.
