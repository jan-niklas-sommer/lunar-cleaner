# E153 — Homebase, Trim-Sheets und industrielle Markierungen

**Stand:** E153-R4, Basis `43872f2` (E150 integriert). Der erste native Vergleich zeigte einen klaren Gewinn durch geprägte Deckplatten und gerahmte Metalloberflächen, aber zwei Mängel: unpassende Trittprägung auf der Arbeitsplatte und kaum lesbare Torbeschriftung im Schatten. R2 glättete die Arbeitsplatte und montierte eine integrierte Leuchtleiste. Ein zusätzlicher gerichteter Decken-Inspektionsspot (R3) veränderte im tatsächlich gerenderten Vergleich kein Pixel. R4 entfernt diesen Spot wieder und behandelt nur Servicetor und Warnplatte als kontrastreiche gedruckte Emaille (Elfenbein bzw. Amber). Die sichtbare Beschriftung bleibt im vorhandenen Schatten lesbar; kein zusätzliches Licht und keine emissive Vollfläche. Die exakte native R4-Aufnahme ist byte-identisch mit der zuvor visuell abgenommenen R3-Aufnahme mit neuer Emaille-Textur.

## Konstruktion und Editierbarkeit

Die Station benutzt weiterhin die autoritative E80/E81-Geometrie. E153 teilt breite Originalflächen innerhalb ihrer Ebene auf, ersetzt die sichtbaren Beschriftungsflächen durch gedruckte Emaille und belässt Kollision/Spielwerte/Speichern/Koop unverändert. Die Werkbank hat rechts eine tatsächlich hohle Servicekammer mit geführter, in den oberen Möbelraum zurückfahrender Lamelle. Die Markierung ist Teil der bewegten Fläche. Die Dekorbewegung leitet sich aus der realen Position verbundener Spieler ab. R2 glättet Arbeitsplatte und Regal und montiert eine schmale Arbeitsleuchte unterhalb des vorhandenen Tischrands. R4 erhält die kontrastreiche Emaille auf der massiven beweglichen Plakettenfläche, ohne zusätzlichen Deckenspot. Keine Änderung an globalem Licht oder Weltpalette.

[Quellen, Lizenzen und UV-Vertrag](../../../assets/materials/trims/station/README.md).
[Streiflicht-Studioprüfstand](pbr_grazing.jpg) und [Detail](pbr_detail.jpg) prüfen die selbst erzeugten PBR-Register an echten abgeschrägten Flächen, sind **kein Spielnachweis**.

## Reproduktion und Technik

```powershell
$env:CARGO_TARGET_DIR='<gemeinsames Ziel>'
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_INCREMENTAL='0'
cargo rustc --manifest-path Cargo.toml --locked --offline --bin eisplanet -j4 -- --cfg eisplanet_e153_r4
cargo test --manifest-path Cargo.toml --locked --offline --bin eisplanet -j4 models::home_base -- --nocapture
python assets/materials/trims/station/validate_atlas.py
```

R4 Build erfolgreich, **SHA-256** `cb343472380881d3a7acb0f89c996ac07d26cd83be620f50abc03ca28ac89dd5`. Native gezielte Tests: **4 bestanden, 0 fehlgeschlagen**, 159 gefiltert: kompletter Stationsmesh samt autoritativer Maße, finite Normalen/Vertices/UVs/Tangenten, Flächenerhalt der Trim-Partition, sichere Registergrenzen, bewegte Lamelle an 21 Stellungen (inklusive Beschriftung), Vorschau verändert keinen Spielstand. Zwei bereits bestehende Compiler-Hinweise in `fx/speed.rs` und `player/jetpack.rs`; keine E153-Warnung. Sämtliche 6 Texturmaps sind 512², Mip-Guard und Normalen mit `validate_atlas.py` geprüft. Theoretische GPU-Texelnutzdaten 8.380.416 B einschließlich 5 Mips (ohne Treiber-Overhead).

Für native Aufnahmen ein frisches isoliertes Profil (`LOCALAPPDATA`) und ein neues PNG-Ziel verwenden. `EISPLANET_REVIEW_CASE=station:play` nutzt den wirklichen Solo-Knopf, A/S-Bewegung und Mausblick (keine Teleportation). `station:bench`, `station:cover-open` und `station:flight` sind opt-in native Vorschauansichten desselben geometrischen Stationsmodells. `EISPLANET_REVIEW_SEQUENCE=<neuer Ordner>` liefert wirklich gerenderte Einzelbilder über den Verlauf. Keine persönlichen Speicherstände.



## Tatsächliche native Prüfung

- [Vorher/Nachher](native-comparison.jpg) und [Deck-Detail](deck-detail.jpg): identische gespeicherte Welt und optisch ausgerichtete Spieleransicht (keine behauptete Pixelidentität), keine Farbkorrektur. Vergleichs-Binary E147 SHA-256 `2e5c615489fdbc3ceda07a29c7fd571d85060b1008ba71bd51e33171aea693f8`, Stationsgeometrie davor unverändert. Isolierter Test-Spielstand `fixture-station.eis`, SHA-256 `44c050fbe460a590e708b17608e20448736fa5ddeaf993e827c0aeee5a90421b` wird absichtlich nicht eingecheckt. Beide Programme öffnen ihn per `--load-save fixture-station.eis --solo` und erfassen nativ. Gewähltes Paar: E147 nach 320 Frames, E153-R4 nach 1600 Frames; Startpunkt, Kreuz, grüner Marker, Lampen und Geländer sind optisch gleich positioniert. Zwei weitere Aufnahmen zeigten abweichende Kamerawinkel durch native Mausbewegung beim Laden (E147 1600 und E153-R4 320); diese wurden verworfen. Der Speicherstand allein garantiert keine Kamera-Sperre. E147-HUD und spätere E145/149-Integration unterscheiden sich, sind nicht Teil dieses Tickets.
- [Serviceplakette und Abdeckung](service-cover.jpg): native Menü-Station bei identischer Kamera. R1/R2 zeigen die tatsächlichen Schwächen; R4 zeigt neue gedruckte Beschriftung geschlossen und die reale Lamelle geführt in der oberen Tasche. R2 und R3 hatten identischen PNG-Hash `1c7ba4fe…` (kein Nutzen des neuen Lichts). Die abgenommene R3-Aufnahme mit der neuen Drucktextur und finale R4-Aufnahme haben exakt denselben SHA-256 `4590ec173f77c30f7e2b07b703cb9eaa469ffacccbc85a8be36987acfb7af780`.
- [Tatsächlicher Solo-Spieler](actual-player.jpg) und [Bewegung](cover-motion.jpg): native Menüauswahl, echte Eingabe A/S und Mausblick bis zur Station; lokaler Zielpunkt `(-3.44959, 2.8, 2.68788)`. Das Spiel meldet die tatsächlich durch Spieler-Nähe geöffnete Abdeckung, Gesamtweg **0,408 m**. Der Bewegungsverlauf (Frames 56/64/72) wurde während desselben Eingaberuns erfasst, kein erzwungener Türzustand in diesem Nachweis.
- [Schrägflug](flight.jpg): 900 tatsächlich gerenderte Frames bei Ultrawide 1706×480 logischen Pixeln; geneigte Ansichten der physischen Deck-/Rail-/Gehäuseflächen. Nachprüfung auf Flächenflicker, unlogische Überlappungen und UV-Dehnung; in den geprüften Ansichten keine sichtbaren Probleme.
- [Native Logauszüge](native-log.txt): GPU, tatsächlich geladene sechs Texturpfade, alle je fünf Mips, Fallname, Framezahl, Spielstand und Deckelbewegung. Die bekannte fehlende Epic-Vulkan-Overlay-JSON verursacht einen allgemeinen Loader-Hinweis, keinen Material-/Renderfehler. Keine fehlenden E153-Assets. Framezeiten in den Logs sind Diagnosedaten, keine isolierte Performance-Messung, weil parallel weitere Builds liefen.

**Grenzen:** Kein neuer gameplayrelevanter Öffnungsmechanismus und kein dynamischer Frost in diesem Ticket; letzterer folgt erst E154. Die explizite Geometrie-/Materialtrennung `Hangar / RoofExterior` ist dafür vorhanden. Kein unabhängiger Koop-Stresstest: bestehende Spielerpositionen treiben die reine Dekorbewegung an, ohne Save oder Protokoll zu verändern.
