# E227: eine Naturidentität vom geschlossenen Eis bis zum freigelegten Modell

Seed 42, echtes R2000-Profil. Der [historische E107-Nachweis](../review/e107/326bfc4/README.md) zeigt die bereits freigelegten Original-GLBs. Er ist **kein** E227-Vorher-/Nachherbeleg. Hier entstehen weder ein neuer Baum/Fels noch eine zweite Kollisions-, Simulations- oder Wachstumsinstanz.

| Objekt | vorhandene ID (Face, X, Y / Hex) | geprüftes Original |
|---|---|---|
| Birke | 2, 1030, 822 / 899 | `birch_a` |
| Felsgruppe | 2, 1032, 824 / 881 | `stone_cluster` |

- Das Saatprofil, Habitat und Manifest bestimmen Art, Modell, f64-Bodenanker, Normalenachse, Drehung und Maßstab auch unter vollständig geschlossenem Eis. Dieselbe Platzierungsfunktion liefert den Vorschau- und Freigabezustand; keine zweite Artenwahl oder Kopie des GLB.
- Bestehendes sparsames Streaming über berührte Felder. Bei stehenden Objekten darf **nur ein rein materieller Nahhinweis** früher sichtbar werden: am betroffenen echten Wurzelpunkt muss bereits abgetragen worden sein, die Restdicke unter der tatsächlichen Modellhöhe liegen und der stabile Boden das Objekt auch nach der Freilegung tragen können. E108 schließt zukünftigen Meeresboden aus. Sichthilfe ist keine echte Durchsicht oder Physikfreigabe. Bodendecker behalten die vorhandene Restdickenschwelle.
- Der Marker liefert ID, Bodenanker, Bodennormale, Yaw, reale skalierte GLB-Fußabdruckbreite (Radius) und Höhe. Für den GLB gilt weiterhin die vollständige Freigabe des E104-Fußabdrucks einschließlich Straßenreserve. Der Renderer soll **keine zweite Baumkontur** über den freigelegten GLB legen.
- Produktive Form/Distanzausblendung und Speicherlayout des Eis-Shaders gehören zum gemeinsamen E227-Materialpaket. Keine personenbezogene Sichtfreigabe, Schmelzbilanz oder auf zwei physische Rechner verteilte Session wird aus dem CPU-Test abgeleitet.

**CPU-Reproduktion (ein kombinierter Build):** `cargo test e227_real_birch_and_rock_frozen_thinned_released_and_rejoined`. Der Test plant die Dosis aus den echten Zell-/Materialkosten, sendet normale bestätigte E97-Treffer und prüft je realem Wurzelpunkt ca. 250 mm Resthöhe (statt 20 mm für den bisherigen Bodenfarbton). Phasen: unberührter Seed, echte bestätigte Ausdünnung, derselbe Zwischenstand bei Gast nach Live-Delta und bei neu beigetretenem Gast, vollständige E104-Freilegung. Jeweils dieselbe ID/Variante/Anker/Rotation/Skala; keine vorzeitige Modellfreigabe. Zusätzliche Rückversicherung: `cargo test e107_six_native_regions_and_ecotone_survive_host_guest_delta_and_fresh_rejoin`.

**Abnahmestatus:** Für einen Abschluss sind tatsächliches CPU-Ergebnis und ein integrierter nativer Vergleich der gleichen Kamera/Objekte vor, während und nach dem Schmelzen erforderlich. Der historische Released-Screenshot, Format-/Diffprüfung und eine berechnete Silhouette ersetzen diese Bildabnahme nicht. Hier kein GPU-Lauf oder neuer Asset-Import. Übrige E227-Gates separat.
