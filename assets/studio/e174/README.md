# E174 · Native geprüfte LOD-Varianten

[**catalog.json**](catalog.json) liefert die unmittelbar verwendbaren, Asset-Wurzel-relativen Pfade, ursprünglichen Quellen, SHA-256, Dreiecke, Mesh-Payload, Hin- und Rückschwellen. Die Original-GLBs bleiben die kanonische Nahstufe. Es wird **kein** vorhandenes manuelles LOD überschrieben; keine automatische Registrierung in `main.rs` oder der Produktions-Registry.

Fünf reduzierte GLBs, je mit E167-Manifest inklusive originalem Assetpfad/SHA. Nur die für diese unveränderten GLB-Pfade notwendigen, byte-identisch kopierten Texturabhängigkeiten pro Gruppe im `textures/`-Ordner; keine duplizierten LOD0-Originalmodelle. Die Hashnamen teilen Texturbilddateien zwischen den Varianten derselben Gruppe. KTX2 der Natur bewahrt die vorhandene RGBA8/Zstd-Mipkette. Kein neues externes Asset heruntergeladen.

## Quellen und Lizenz

- Fahrzeug/G-Klasse und Speichermaschine: Originale des Eisplanet-Projekts, bestehender [Modellvertrag](../../models/registry/README.md), dort dokumentierte ursprüngliche Projektmaterialien. Nur Teilvereinfachung vorhandener Geometrie, keine neue Drittquelle.
- `pine_b`: bestehender E92-Katalog, Quelle `PineTrees` von **Quaternius**, CC0-1.0; ursprüngliche Texturen/Quellen bleiben im [E92-Ledger](../../nature/manifest.toml) und [E92-README](../../nature/README.md) nachgewiesen. Unveränderte Texturbytes geteilt, vollständig erhaltene Nadelprimitive, reduzierte Rinde.

[Native Sichtbelege, geprüfte Kosten, Regressionen](../../../docs/studio/e174/README.md). [Ausführbarer Erzeugungs-/Kuratierungsworkflow](../../../tools/studio/lod/README.md). Die geprüften Stufenschwellen sind projizierte Pixelgrößen, nicht fest in die Spielphysik zu übernehmen.