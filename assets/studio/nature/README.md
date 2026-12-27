# E168 – Lichtung und Felsküste

Zwei handkomponierte Gruppen als visuelle Rezepte. E92/E107 bleiben die einzigen Modellquellen. Keine neuen GLBs, KTX2-Kopien oder externe Downloads.

Die Originalseiten der [Ultimate Stylized Nature](https://quaternius.com/packs/ultimatestylizednature.html) und [Stylized Nature MegaKit](https://quaternius.com/packs/stylizednaturemegakit.html) wurden am 27.12.2026 erneut geprüft. Beide kennzeichnen das Angebot mit CC0; beim MegaKit ist nur ein Teil kostenlos verfügbar. Der vorhandene autoritative Bestand reicht aus, um diese beiden Gruppen ohne weitere Paketdownloads zu bauen.

## Referenz und Bearbeitung

Die [E226-Referenz](../../../tickets/E226.md) ist eine Art-Direction-Referenz, **kein** Asset. Eigene Komposition: heller, farbiger Boden; dunklere, organisch gruppierte Kronen und freundliche Blütenakzente. Für Felsküste niedrige Uferstufen und kleinere Steine vor dem hohen Felsrücken. Terrain/Wasser in der Probe demonstrieren die Verankerung, sie sind keine neuen Spielsysteme.

Die Modell-Dateien, Originaltexturen, Alpha-Masken, Normalen, Mips, Bodenanker und Quell-Lizenzen bleiben byteidentisch. Anpassungen sind ausschließlich in den Platzierungen: gewichtete Varianten, isotroper Maßstab, Yaw, handgesetzte x/z-Anker und ausgewählte lineare RGB-Faktoren an Blatt-/Grasmaterialien. Kein bestehender StandardMaterial-Handle mutiert, keine neue Textur. Der Beispielrenderer teilt Materialvarianten über den Schlüssel (Originalmaterial-ID, Palette).

## Quellen je referenzierter Variante

| E92/E107-Key | Assetpfad relativ zu assets/ | Quelle und Lizenz | SHA256 (Original im Repo) |
|---|---|---|---|
| birch_a | `nature/models/birch_a.glb` | [Quaternius / BirchTrees](https://quaternius.com/packs/ultimatestylizednature.html) · CC0-1.0 | `3a51d4985dbdbc1de17dee709b9edb6ac163659d07825e01079da68aa20204d0` |
| birch_b | `nature/models/birch_b.glb` | [Quaternius / BirchTrees](https://quaternius.com/packs/ultimatestylizednature.html) · CC0-1.0 | `7837814d9d424574ce6d792fb675d0d3e5dd9905e489349283d145326683575d` |
| bush_a | `nature/models/bush_a.glb` | [Quaternius / Bushes](https://quaternius.com/packs/ultimatestylizednature.html) · CC0-1.0 | `718247635ef032f6ee341b083159ed28bb79fd0d9382b03dd3142f3c2f757415` |
| bush_flowering | `nature/models/bush_flowering.glb` | [Quaternius / Bushes](https://quaternius.com/packs/ultimatestylizednature.html) · CC0-1.0 | `b8d104c1b17c20238cdf0f2d4625718215f2f905a2f981b589080ab0641ad2c8` |
| coastal_reed | `nature/models/coastal_reed.glb` | [Eisplanet / original procedural forms / E107_original](https://creativecommons.org/publicdomain/zero/1.0/) · CC0-1.0 | `012f0014a1efe5eaf5f2c725eec1168c97a1a826b6cac6c4a6b8a6af2ad6df2b` |
| dry_tuft | `nature/models/dry_tuft.glb` | [Eisplanet / original procedural forms / E107_original](https://creativecommons.org/publicdomain/zero/1.0/) · CC0-1.0 | `4a4db3ffb81d7fe857641f9a91bb52f1ef16bbf69fedeb298cd01193ef72fedc` |
| grass_sparse | `nature/models/grass_sparse.glb` | [Quaternius / Grass](https://quaternius.com/packs/ultimatestylizednature.html) · CC0-1.0 | `83ffa0645e599ea624464424689e5a9034d2a66b1fc8b461cea2f75d3b66ede2` |
| moss_patch_a | `nature/models/moss_patch_a.glb` | [Quaternius / Grass](https://quaternius.com/packs/ultimatestylizednature.html) · CC0-1.0 | `541f7a7bc1296214d8d8f861ac5f45bee4955ff3813a749a61b1fad34cc5c857` |
| pine_a | `nature/models/pine_a.glb` | [Quaternius / PineTrees](https://quaternius.com/packs/ultimatestylizednature.html) · CC0-1.0 | `bbe77872e49ebafb289d2e037159018afbd0065c5e4c2be9ee2ed7b03030e35d` |
| pine_b | `nature/models/pine_b.glb` | [Quaternius / PineTrees](https://quaternius.com/packs/ultimatestylizednature.html) · CC0-1.0 | `366f6a564385355d5d2861738cd432c72a699a0a87e1cdc8b1a81b364efaa919` |
| pine_sapling | `nature/models/pine_sapling.glb` | [Quaternius / PineTrees](https://quaternius.com/packs/ultimatestylizednature.html) · CC0-1.0 | `cf265deaaa667c961477b0a1ba1a1a61015aa672aef41bc1b3ec4bab38fdecd2` |
| pine_sparse | `nature/models/pine_sparse.glb` | [Quaternius / PineTrees](https://quaternius.com/packs/ultimatestylizednature.html) · CC0-1.0 | `5f3baa8a1b70332d8d2b06981bc8690705d8c471f37465ab0484262ec3de08bc` |
| plant_flowering | `nature/models/plant_flowering.glb` | [Quaternius / Bushes](https://quaternius.com/packs/ultimatestylizednature.html) · CC0-1.0 | `a8ba681035e08788058339eb6cc3eb71cc14b3aaa08504a09a26e1fd6d0c39c5` |
| stone_a | `nature/models/stone_a.glb` | [Quaternius / Rocks](https://quaternius.com/packs/ultimatestylizednature.html) · CC0-1.0 | `3666bc7b1b265afdf6426c489a3d720dad2cef6d6f6641aee98835d6e4874a16` |
| stone_b | `nature/models/stone_b.glb` | [Quaternius / Rocks](https://quaternius.com/packs/ultimatestylizednature.html) · CC0-1.0 | `f9e1fa05a92edb17e22692bb2023e5fa4509144989b78313acc54bb1ec34078d` |
| stone_cluster | `nature/models/stone_cluster.glb` | [Quaternius / Rocks](https://quaternius.com/packs/ultimatestylizednature.html) · CC0-1.0 | `0315711a147e7c7a5499cd1aa513837f4c57bb1da57d288925b7156f14380f47` |
| stone_tall | `nature/models/stone_tall.glb` | [Quaternius / Rocks](https://quaternius.com/packs/ultimatestylizednature.html) · CC0-1.0 | `84c42a0e2190e7ebf866a4f28102db5369e2dc5028d499caf58ce20f03eb5aec` |

Vollständige Download-Pfade der ursprünglichen E92-Importe, Quellmesh-Namen und Konvertierung: [Naturmanifest](../../nature/manifest.toml), [E92-Importvertrag](../../nature/README.md).

## Nutzung / E175, E178 und E188

Die visuelle API liegt in `src/studio/nature/mod.rs` (`NatureLibrary::load(asset_root)`, `instances(group_id, seed)`). Gruppen-IDs sind stabil: `forest_clearing`, `rocky_coast`. `Group.title` dient der Vorschauauswahl, `extent` ist die Dekor-Halbausdehnung in Metern. Die Ausgabe enthält visuelle Identität, Original-Assetpfad, Anchor-Namen, Maßstab, Yaw, Höhen-/Radiusgrenzen und Farbvariante. Die Gruppenvorschau kann sämtliche Instanzen im gewählten Rezeptrahmen zeigen. `transform_on_surface(ground, local_up)` orientiert den lokalen +Y-Anker auf den vom Aufrufer bestätigten Bodenkontakt, auch auf gekrümmter Welt. Der Aufrufer liefert bereits den Welt-Raum-Anker; x/z-Offset nicht nochmals addieren. Keine unbekannte ID wird still durch Ersatzmodelle ersetzt.

Der Core behält die Entscheidung, welche Stellen aufgetaut/begehbar sind, Kollision, Replikation, Chunk-Platzierung, LODs, Weltfarben und Spielregeln. E178 liefert seine Spurkontakte aus der tatsächlichen Weltoberfläche, nicht aus diesem Art-Paket; die Gruppen stellen keine eigene Schnee-/Terrainmaske bereit. E188 kann die Originalquelle und diese Rezeptdatei im Viewer-Pipeline-Audit nachverfolgen. E189 bündelt die Module; E191 übernimmt die Einbindung ins Spiel.

Die konservativen Platzabstände werden zusätzlich für alle gewichtet möglichen Modelle getestet. Der Kronenradius beschreibt die visuelle Silhouette, nicht den Kollisionsträger. 20 % davon ist im Test nur eine Näherung für Wurzel-/Stammkontakt, keine Live-Physik.
