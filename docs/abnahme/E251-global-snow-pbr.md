# E251 - opaker Bodenschnee, gemeinsame PBR-Oberfläche (Quellstand)

Nur der tatsächlich gestreamte, kanonische `GlobeSnow`-Shell im expliziten Native-Fieldbook bekommt eine gemeinsame erweiterte StandardMaterial-Instanz. Low, fremde/Legacy-Pfade und fehlende oder ungeeignete Texturen bleiben beim originalen opaken Material. Der vorhandene Deckschnee-Farbverlauf und wärmere feste Schneespur bleiben sichtbar; kein Maskenwechsel, keine transparenten Zellen, keine neue Geometrie, kein Ändern der UVs, Normals oder Mesh-Handles. Bestehende Frost-/Area-/Collision-/LOD-Owner unverändert.

## Anschluss (Hauptagent)

In `examples/support/forest_session_visuals.rs` als Schwester des vorhandenen Native-Sky-Pfads deklarieren:

```rust
#[path="forest_session_snow_material.rs"]
mod native_snow_material;
```

In der **einen vorhandenen** `native_visuals::install` vor/nach den anderen nativen Material-Plugins `native_snow_material::install(app,&root);` aufrufen, bevor `root` an `ToolPresentation(root)` bewegt wird. Kein zweiter Aufruf im Beispiel-Einstieg. Startup nutzt die unveränderten Originalpfade `forest/claude/texturen/schnee_{basecolor,normal,orm}.png` mit denselben sRGB/linear-/Repeat-Einstellungen wie E281; tatsächliche vollständige Mip-Kette abwarten. Existierender Cozy-Mip-Plugin/Asset-Staging-Shaderclosure. Der neue Shader `forest_preview/global_snow.wesl` muss im echten Package stehen.

Synchronisierung exklusiv PostUpdate nach Transform-Propagierung und vor AssetEventSystems/CheckVisibility (Materialänderungen können im selben Frame für die Extraktion veröffentlicht werden). Nur aktueller exakter `GlobeSnow.resident`-Child: aktive Earth Entity/Request, exakter Mesh-Handle, ChildOf/identity Transform, kanonischer StandardHandle statt `fleet::mask`, tatsächlicher Parent- und Child-GlobalTransform zur echten Chunk-Basis. Ungewisse Resident-Fälle bleiben Standard. Statischer Origin einmal pro bestätigtem Mesh. Ein Material erhält die tatsächliche Stream-Frame-Rotation und den Ursprung; keine Mesh-UV-Uploads und kein neues Material je Chunk/Frame. Body-space Reprojektion hat bei 2-km-Radius Sub-mm-F32-Rundung und deshalb kein LOD-/Chunk-Tiling; die echte Native-Prüfung muss Rebase/Naht optisch abnehmen. Low restauriert nur unseren eigenen Handle auf das exakte ursprüngliche Mesh, nie fremde Materialien.

Shader nutzt vorhandene drei Originalmaps, weiche signed triplanare Gewichte, reale Projektionsableitungen und progressive Detail-Ausblendung. Balanced geringere Stärke/Distanz als High, Low ohne Shader. R des ORM multipliziert vorhandene diffuse Occlusion (auch SSAO bleibt), G moduliert tatsächliche Rauheit, Schnee bleibt dielektrisch. Der Normalmap-Gradient wird begrenzt auf die Tangente der echten Oberflächen-Normale und in Beleuchtungskoordinaten zurücktransformiert. Geometrische Schatten/Depth-/Normal-Prepass unverändert. Kein künstliches Emission-/Glitzer-Signal und keine erfundene Lichtquelle. 9 gefilterte Texture-Lookups nur in sichtbaren Detailpixeln; GPU-Kosten noch nicht gemessen.

## E250 echte gebündelte Native-Abnahme (Kollege)

- Hauptagent muss tatsächlichen Anschluss + aktuelles gepacktes `global_snow.wesl` nachweisen. Lauf im bereits vorhandenen gepackten Native-Fieldbook mit `FOREST_FIELDBOOK=1` und `FOREST_VISUAL_PROFILE=balanced` bzw. `high`/`low` laut aktuellem Launcher; keine zusätzliche Testinstallation auf Jans PC. Die tatsächlichen verwendeten Original-Map-Handles inklusive sRGB/linear, 512/1024 und kompletter Mips checken; WESL/PBR-Pipeline darf weder Compile-/Bindfehler noch verlorene Meshes zeigen.
- Low/Balanced/High im vorhandenen Feldbuch umschalten, identische Geometrie/Schneekontur und vollständig opakes Material, sichtbare gemalte kalte Schneeoberfläche/Roughness/Mikrodetail statt Plastik; gewollter wärmerer Straßenton bleibt. Low ist exakt ursprüngliches Standardmaterial, kein Legacy-Mask-Versatz.
- Gleichen echten Schnee-Edge/Chunkübergang und Nah-/Fern-LOD von beiden Seiten, Bewegung/Rebase, frisch geschmolzene kleinteilige Kontur, erneuten Chunk-Aktivierungs-/LOD-Tausch und Rejoin prüfen. Keine UV-Sprünge, Lichtflackern, Naht, Löcher, Blend-Popping, falsche Schalenabdeckung oder Geometrieänderung. Bei Detail-Reprojection kein sichtbares Wandern im Body-Space.
- Vorher/Nachher-Bildvergleich, gezieltes GPU-Profil in Balanced/High gegenüber Low, tatsächlicher PBR-Shader und gleiche native Kameras/Effekte. Eine gemeinsame Materialinstanz und kein Frame-weise Mesh-Upload oder doppelter Meshbestand; Shaderkosten/Mip-Verhalten dokumentieren. Keinen lokalen GPU-/CPU-Test hier ausgeführt; E251/E250 bleiben bis echte Belege offen.
