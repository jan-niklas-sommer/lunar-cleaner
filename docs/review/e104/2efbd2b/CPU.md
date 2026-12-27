# E104/E107: echte Seed-42-Kandidaten für Waldlichtung und sechs Biome

**Integrierter Buildstand:** `2efbd2b`, 27.12.2026. **Status:** technische Auswahl und Freigabe auf tatsächlichem Abtrag geprüft. Keine native visuelle oder Koop-Abnahme behauptet; E104/E107 bleiben offen.

Die vorherige native Grabenprobe zeigte tatsächlich fünf Naturinstanzen, aber im Bild nur kleine Pflanzen und blühende Büsche. Eine repräsentative Waldlichtung mit Baum war damit nicht belegt. Der separate Review-Stand `3ad37f5` wählt deshalb ausschließlich vorhandene Seed-Kandidaten, deren wirkliche Klima-/Habitatwahl, Modellvariante, tatsächliche Bed-Normale, Maßstab, Anker und notwendige Freifläche bereits passen. Er setzt keinen Baum, kein Modell und keine Freigabe per Skript. Nur der getrennte Teststand liefert beschleunigte echte thermische Angebote an `VolumeRound.process`; der Produktions-Evaluator entscheidet anhand des wirklichen verbleibenden Volumens, ob derselbe Kandidat freigelegt ist. Normaler Spielablauf und frühere Graben-Kamera bleiben unverändert.

## Tatsächlich ausgeführt

Der bereits gebaute Test-Harness des integrierten Builds lief direkt, ohne neue Kompilierung oder GPU-Aufnahme:

```powershell
& $testExe --exact 'review_ui::volume_review::tests::seed42_grove_plan_keeps_identity_and_releases_real_tree_after_heat' --nocapture
& $testExe --exact 'review_ui::volume_review::tests::seed42_six_biomes_release_characteristic_real_candidates' --ignored --nocapture
```

`seed42_grove_plan_keeps_identity_and_releases_real_tree_after_heat`: **bestanden, 0,24 s**. Vorher-, Boden- und Flugplan wählen dieselbe echte Kiefer `pine_b` (Kandidat Face 4 / x 668 / y 1157), identische Bodenkamera vor/nach Abtrag. Vorher echte Restdicke > 0,24 m. Nach tatsächlichem Abtrag 320,040947 m³ meldet der Produktions-Evaluator `Released`; Art, Bodenposition, Maßstab und tatsächliche Freiflächenanforderung stimmen exakt mit der vorherigen Planung überein. Das ist keine echte Spielzeit oder GLB-Pixelprüfung.

`seed42_six_biomes_release_characteristic_real_candidates`: **bestanden, 0,98 s**. Alle sechs Fälle erzeugen tatsächliche Freigaben; kein Modell wurde künstlich platziert. Integrierte Gesamtsuite zuvor 320 bestanden / 0 Fehler / 9 ignoriert; der hier separat ausgeführte Sechser-Test war bewusst ignoriert.

| Biom | Tatsächlich gewählte Modellvariante | Stabile Kandidaten-ID (Face / x / y) | Maßstab | Freiradius in m | Entfernt in m³ |
|---|---|---|---:|---:|---:|
| Nadelwald | `pine_b` | 4 / 668 / 1157 | 0,90477 | 6,133 | 320,040947 |
| Küsteninseln | `birch_a` | 4 / 943 / 477 | 1,04217 | 5,800 | 243,308051 |
| Trockenland | `pine_sparse` | 4 / 1042 / 938 | 1,12687 | 6,298 | 372,085973 |
| Hochgebirge | `stone_tall` | 2 / 784 / 695 | 1,10560 | 5,800 | 242,127550 |
| Vulkanregion | `basalt_spire` | 4 / 535 / 889 | 1,17893 | 5,800 | 305,877299 |
| Pilzwald | `fungus_spire` | 4 / 400 / 848 | 1,19855 | 6,048 | 248,195854 |

Alle Positionen wurden nach Freigabe exakt mit der vorherigen Bed-Planung verglichen. Echte Positionen (Meter, Planetenmittelpunkt):

```text
Nadelwald     (3.1430826701811037, 1187.2157551954408, 1613.6731864190438)
Küsteninseln  (740.5324677682989, -507.6745989491789, 1785.8120379118782)
Trockenland   (926.7660464871506, 670.2883014191917, 1645.305848335775)
Hochgebirge   (84.29440915475892, 1972.9190213511183, 348.1513113592442)
Vulkanregion  (-368.49122098414244, 624.1076540619323, 1870.0425023138914)
Pilzwald      (-720.5378702107231, 491.11446416318944, 1804.3791435976345)
```

## Native Sichtprüfung (vorbereitet, noch nicht ausgeführt)

Der reproduzierbare [Review-Runner](../../../../tools/review_biomes.ps1) startet ausschließlich ausdrücklich ausgewählte lokale native `--solo --volume`-Prozesse mit getrennten Profilordnern, frischen Ausgabepfaden und fester Seed 42. Das Skript überprüft die SHA des eingefrorenen Builds, stoppt bei einem bereits laufenden Spiel, schreibt echte PNG-Abmessungen/SHA und Protokollzeilen über Kandidaten-ID, Freigabe, GLB-Mesh-Kinder und geerbte Sichtbarkeit, und vergleicht Boden-/Flug-ID sowie Position. Mechanische Szenenprüfung ist keine Bild- oder Koop-Abnahme.

Nur auf freiem Testrechner mit tatsächlich zusammenpassender eingefrorener EXE und Assets ausführen:

```powershell
$exe = '<frozen-game>/eisplanet.exe'
$sha = '<verified executable SHA256>'
# E104, drei native Bilder: intaktes Eis, Waldlichtung, Überflug
& .\tools\review_biomes.ps1 -Exe $exe -ExpectedSha $sha -Commit '<build>' -RunDir '<fresh-grove-evidence>' -Grove
# E107, zwölf native Bilder: Boden und Überflug aller sechs Regionen
& .\tools\review_biomes.ps1 -Exe $exe -ExpectedSha $sha -Commit '<build>' -RunDir '<fresh-biome-evidence>'
# Optional Einzelregion bzw. Ultrawide (eigener neuer Ergebnisordner)
& .\tools\review_biomes.ps1 -Exe $exe -ExpectedSha $sha -Commit '<build>' -RunDir '<fresh-key-evidence>' -Biomes pilzwald -Size 2560x1080
```

Die Bilder müssen anschließend tatsächlich auf passende Silhouette, Bodenanker, Eisüberdeckung, Größe, Wiederholung, Übergänge, Beleuchtung und Löcher geprüft werden. Der separate tatsächliche Host/Gast-/Rejoin-Nachweis desselben Baums ist noch offen; dieselbe reine deterministische Auswahl in zwei Kameraplänen ist kein Ersatz dafür.
