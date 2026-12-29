# E244 - Wiederaufnahme und freigegebene Baumquellen

Stand der Ausgangsprüfung: `7a705be1`, 29.12.2026. Nur der bestehende lokale Checkout, keine zusätzlichen Worktrees oder Build-Caches.

## Umsetzung dieser Runde

- `place_village` prüft jetzt den vollständigen eingefrorenen Gelände-/Feuchtevertrag, nicht nur Seed, Radius und einzelne Ankerhöhe. Die neue Regression `village_rejects_moisture_only_profile_change` wurde geschrieben, aber nicht ausgeführt. Die bisherigen 37/37 CPU-Nachweise zu 72 Dorfankern, 2.830 Wegsegmenten und 288 Portalrouten gelten für ihren ursprünglichen Stand; siehe [Routenbeleg](E244-global-routes.md).
- Der ältere Naturpaket-Prüfer behält nun den booleschen `--fleet`-Schalter bei. Zuvor überschrieb ihn der Python-Quelltext des Flottenpackagers. Diff und Python-Syntax geprüft; die Ausführung und ein Staginglauf bleiben auf der Sammelliste.
- Das globale Spieleinstiegsmodul bindet den bestehenden Dekor-/Terrain-Streamer bereits an. Keine zweite Welt/Registrierung, keine Änderung an Seed, Platzierungsidentitäten oder Layout-Version.

## Verbindlicher Quellenvertrag für die nächste Paketierung

Der Eigentümer hat am 28.12. die detaillierte 18:23-Baumfassung ausdrücklich bestätigt. [E286-Provenienz](E286-tree-provenance.md) enthält den echten separaten Testfeldnachweis. Aus `0f0f728d541ad001b0a14cc68d0cc58eb628e73f` sollen exakt die 13 Baum-/Nadelbaumfamilien (39 GLBs, 15 relative Bildtexturen) benutzt werden. Die anderen 31 Naturfamilien (93 GLBs) und alle bestehenden Gebäude-/Fahrzeug-/Spieler-/Tondateien bleiben unverändert. Kein globaler Quellwechsel auf die gesamte Claude-Bank.

Die Laufzeitpfade `forest/nature/{stem}_lod{lod}.glb` bleiben identisch, sodass Objekt- und Layoutidentitäten unverändert bleiben. Die gepinnten Baumtexturen benötigen `forest/texturen/…` als relative Aliase; bestehende `forest/claude/texturen/…` für andere Modelle bleiben unberührt. Für jedes Ersatzmodell und jeden Alias muss der Manifest-Prüfer realen Quellpfad, Pincommit, Git-Blob und eindeutigen Laufzeitpfad beweisen. Keine Umdeutung des alten Original-Galeriebelegs.

## Noch offen

- Der neue exakte Quellenvertrag wird zunächst vorbereitet; produktiver Packager und unabhängige Manifestprüfer müssen ihn gemeinsam übernehmen. Keine neue Gesamtprobe gestaged. Alte Pakete bleiben unverändert.
- E281: Die dynamische Schneekappe folgt aktiver Geometrie, aber die Legacy-Zapfenauflagen und Stammradien sind nur für die alte Bank belegt. Die HD-Bäume verwenden andere Mesh-/Materialstrukturen (Holz/Laub); der Autorenmanifest-Kandidat ist kein Beweis für Auflagefläche. Vor produktivem Wechsel neue Auflagen und Kollision gegen echte LOD-Geometrie bestimmen, ohne Baumartenpool/IDs zu verändern.
- Native Sammelprobe: in der globalen Welt Seed 42 Wald, Lichtung, Weggabelung, Ufer, sichtbares Dorfportal von Straße hinein und zurück; HD-Baum nah/mittel/fern prüfen (kein Clipping, fehlendes Material, Schweben oder Pop). Bestehende [ältere globale Probe](E244-global-preview.md) und E286-Testfeld nicht als neue globale Abnahme ausgeben.
- Alle neuen noch nicht ausgeführten Prüfungen: [Sammelliste](aufgeschobene-pruefungen.md). E244 bleibt offen.

Der Quellvertrag ist als `tools/forest_owner_tree_bank.py` vorbereitet: `plan_owner_trees`, `tree_texture_dependencies`, `validate_tree_closure`, `TreeAsset.manifest_record`. Er bildet 39 GLB- und 15 PNG-Einträge auf genau 54 kanonische Runtimepfade ab und verlangt echte gepinnte Git-Blobs. Die dazu geschriebenen fünf synthetischen Testmethoden in `tools/test_forest_owner_tree_bank.py` wurden nicht ausgeführt. Nur Python-AST und Diff geprüft. Die produktive Stage-/Verify-Pipeline nutzt den Helper noch nicht; bestehende Pakete nicht umgebaut.

## Kandidaten-Paketierung (Quellcode)

`tools/forest_preview_assets.py` und der bestehende Fleet-Wrapper unterstützen jetzt explizit `--owner-trees` in einer frischen Stage; die Standardbank bleibt unverändert. Kein zweiter Weltmodus. Die 39 gepinnten Modelle und ihre 15 notwendigen Textur-Aliase werden auf eindeutigen kanonischen Runtimepfaden direkt aus Git staged; 93 übrige Modelle aus dem angeforderten Commit bleiben unverändert. Der unabhängige `forest_evening_package_check.py --owner-trees` rekonstruiert den Pin-/URI-/Hash-/Manifestvertrag; der bisherige strenge Galerie-Auditor lehnt Kandidaten ausdrücklich ab. Statische QA verglich am Zwischenstand `91d3bb4a` die 93 nicht-Baum-Git-Blobpfade mit der ursprünglichen freigegebenen Galerie `ee089a17a467870c480bbabc21356eef60918172`: 93 vs. 93, keine abweichenden Blobpfade. Spätere Änderungen müssen weiter über die Galerie-Freigabe geprüft werden. Keine Stage, EXE, Verify-Ausführung oder native Abnahme; E281-Anker und Produktivumschaltung bleiben offen.

Der unabhängige Kandidatenprüfer gleicht jetzt zusätzlich die 93 nicht-Baum-OIDs mit dem freigegebenen Galerie-Commit ab und rekonstruiert deren 31 SHA-Familienketten aus den bereits hashgeprüften Nutzdaten. Prüfausführung weiterhin ausstehend; der historische all-44-Standardbeleg und E281 bleiben getrennt.
