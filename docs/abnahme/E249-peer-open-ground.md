# E249 – Vorarbeit für echte entfernte Boden-Wärme (Original-Natur-Hüllgrenzen)

**Quellstand, keine Aktivierung und keine technischen/native Tests.** Die entfernte Host-Bewegung und ihre bereits existierende kanonische Dorfstütz-Quelle gehören zu einem separaten tatsächlichen Owner. Bestehende >10m-/Scene-/Rollen-/Quarantäne-Grenzen werden hier nicht verändert. Keine neue WorldSurface, Rendererregistrierung, Raumflug-/Waffenlogik, Zahlungsquelle, Assetkopie, Spielstandmigration oder Remote-Hitbehauptung.

Die kanonische Terrain-/Frostabfrage ist bereits body-space, tatsächlich global und unabhängig vom sichtbaren Host-Chunk. Das allein reicht **nicht** für optischen Remote-Kontakt: `SessionHostRouter` verwendet bisher die lokale sichtbare `SceneContactQuery`; fehlende entfernte Geometrie kann dort durch eine leere Trefferliste zu `GroundFirst` werden. Ein authentifizierter PeerPose und gültiger Bodenkontakt beweisen nicht, dass die wirkliche Schuss-/Wärmesicht auf entfernte Original-Geometrie frei ist.

## Tatsächlicher erster unabhängiger Baustein

`src/forest_planet/global_peer_open_ground.rs` liefert ausschließlich einen echten, opaken **statischen Original-Natur-Hüllgrenzenindex**, noch keinen Kontakt oder klare Szene. Der vorhandene `VerifiedOwnerTreeBank` umfasst 147 exakte Git-Blob-Pins: 132 echte Modelle (44 kanonische `approved_species` × 3 LOD; darunter auch 31 Nicht-Hochdetail-/Nicht-Holzfamilien) plus 15 Baumtextur-Aliase. Die bisherigen 13 vermessenen HD-Woody-Familien aus `owner_tree_bank_pins.rs` sind nur LOD0-Holzteile; sie allein schließen weder Laub noch bodennahe Sträucher/Gräser/Pilze/Steine oder die anderen beiden LOD-Silhouetten ein. Keine geratenen Modellradien.

- `OriginalNatureEnvelopeBuilder::begin(world,root)` bindet den tatsächlich installierten validierten HD-Bank-Token, kanonischen Root und dessen exakte Profil-ID; verlangt vollständige, eindeutige kanonische Familienzahl 44 sowie die exakten 132 bekannten Bankpfade. `next()` liefert ausschließlich den nächsten tatsächlichen Original-`forest/nature/<stem>_lodN.glb`-Pfad. Der später explizit zuständige Native-Owner kann genau eine echte Scene(0) per vorhandenen AssetServer laden bzw. wiederverwenden. Hier wurde keine dieser Quellen geladen.
- `capture_loaded(world,handle)` akzeptiert ausschließlich genau den erwarteten vorhandenen, vollständig importierten Scene(0)-Handle mit identischem Pfad, Label und Source und aktuell unverändertem geprüften Originaldateistempel. Traversiert den tatsächlich importierten WorldAsset-Quellgraph komplett mit realen Transform-Kompositionen, ohne zweite Szene zu spawnen. Jeder tatsächlich vorhandene Mesh3d-Primitive muss zum selben Originalpfad gehören. Alle realen CPU-Positionsvertices und gültigen TriangleList-Indizes werden geprüft, auch verborgene und unbenutzte Positionen für eine konservative Obergrenze; keine bloße GLB-Metadatenbox. Misst transformierte statische Min/Max/Radius um den tatsächlichen originalen Model-Holder-Ursprung. Negative/reflektierte, aber gültige nichtsinguläre Node-Transforms werden real angewandt. Keine zusätzliche transformierte Vertexliste oder Triangelsammlung. Kein frei eingegebener Radius/Vertrauens-Boolean.
- Feste Quellen- und Arbeitsgrenzen: max. 8.192 Sourcenodes, 262.144 tatsächliche Positionswerte, 786.432 Indexelemente, 512 Mesh-Instanzen je Quelle, 8.192 eindeutige Meshasset-IDs im gesamten Index. Keine abgeschnittene Teilmenge. Fehler/fehlende CPU-Meshes/Source-ID-Duplikat/fehlende LOD führt zu fehlender vollständiger Veröffentlichung. Statische Modelausdehnung muss endlich sein; 128m ist reine numerische Sperrobergrenze, **keine angenommene Geometriegröße**.
- `finish(world)` gibt ausschließlich nach exakten 44×3 vollständigen Quellen und erneut überprüften regulären Originaldateistempeln `VerifiedOriginalNatureEnvelopes` zurück. Familienunion enthält alle drei tatsächlichen LOD-Quellen; gemessener kugelförmiger Abstand mit aufwärts gerundetem Radius, skaliert maximal mit dem bestehenden echten `nature_species`-Scale-Cap. Damit bleibt die reine statische Quelle auch beim LOD-Dither-Mischbild vollständig abgedeckt. Keine unveröffentlichte LOD als vermeintlich frei.
- Es verbleiben lediglich immutable statische Model-Hüllwerte, Source-/Meshasset-IDs und tatsächliche Inventarzähler (keine gehaltenen starken Source-Handles oder Cachekopie). `family`/`source` lesen weiterhin nur den exakten aktuellen Bank-/Dateistempel; `max_scaled_static_radius` revalidiert alle Bankpfade für eine seltene Patchvorbereitung, nicht pro Wärme-Ray. `owns_scene`/`owns_mesh` + `invalidate` sind die konkrete Schnittstelle zum späteren bestehenden AssetEvent-/Bank-Lifecycle. Der spätere tatsächliche native Owner muss einen geänderten Source-Asset/Banksource sofort verwerfen; kein Hot-Reload-Reparieren oder stilles Wiederfreischalten. Der Builder muss bei Veränderung eines bereits gemessenen Originalassets ebenfalls verworfen werden.

## Weitere zwingende tatsächliche Belege vor optischer Freigabe

Statische Originalnatur ist ausdrücklich **nicht** die komplette Kontaktgeometrie. E281-Kappen und Eiszapfen haben zusätzliche reale Ausdehnungen aus den originalen Quellmeshes und bestehenden tatsächlichen dynamischen Cap-/Icicle-Generatoren; keine geratenen Zusatzradien übernehmen. Dasselbe gilt für die originalen Dorf-Gebäude-Basis-/Frost-GLBs, realen Treppen, Original-Homebase-/Tür-/möglichen Stationsbestand und tatsächliche aktuelle mechanische bzw. bezahlte Strukturen/Roboter/Fahrzeuge/zweiten Körper. Die tatsächlich ausgewählte erste HD-Netzvariante schließt einige Systeme ausdrücklich aus; daraus keine universelle Freigabe anderer Profile ableiten. Vorhandene originalverifizierte Geometrie- und canonical support-Owner weiterverwenden, nicht neu modellieren. Die Hüllgrenze allein ist auch kein sichtbarer ObjectFrostContact, keine neue physische Wand und kein Terrain-Grant.

Ein späterer ausschließlich direkter offener Terrain-Startsubset benötigt:
1. Tatsächlich ausgewähltes und freigegebenes immutable HD-Netzprofil, tatsächliche authentifizierte Host-Peer-Bewegung (Binding/aktuelle post-tick-Pose/Camera), gleiche kanonische Terrain-/Layout-/Frost-/Quellen-/Markfront, echte Zeit/Sitzungsbindung. Nur echtes Peer-Floor-/Stand-Witness für den bereits vorhandenen Hauch-/Feuerstein-Reach; keine clientgesendete Pose.
2. Dieselbe begrenzte kanonische Vegetationsprojektion aus `project_vegetation_only` + `nature_species` + `DecorBodyPose::plant` über eine ausreichend erweiterte Geodäsiepatch-Coverage; **alle** potenziellen Originalankertypen, nicht nur woody, plus vollständige deterministische Dorf-/Base-/paid-Topologie und deren echte Originalhüllquellen. Cache nur bei tatsächlichem Peer-Patchwechsel aktualisieren, kein Vollglobus-Render-/Rasterwork.
3. Der vollständige effektive Eye-to-Ground-Ray (inkl. Standing-Reach) muss durch die tatsächliche vollständig zertifizierte Coverage führen und außerhalb sämtlicher konservativer Original-/dynamischer-/aktueller Körper-Hüllen liegen. Bei Überlappung/ausgeschöpftem Budget/fehlender Originalquelle heißt das ausschließlich **unverfügbar**, weder erfundener Wall-Hit noch bestätigte leere Luft, Miss, NoContact oder verbrauchter Feuereffekt. Nur tatsächlich freier Teilbereich könnte später freigegeben werden; kein Ersatz durch leere lokale ECS-Tags.
4. Derselbe vorhandene `global_object_heat` / `global_heat::first_ground_contact` rechnet erst dann den echten aktuellen Terrain-/Frostkontakt; `GlobalRouteBridge` kontrolliert ihn nochmals gegen die tatsächlich ausgewählte originale Puls-/Reach-/Catalog-/Frostquelle. Eine tatsächliche neue Bodenquittung und ihre Auszahlung bleiben ausschließlich beim bestehenden Host. Remote-Objekte, Cap/Laub/Dach-Treffer und verzögerte konfigurierte Effekte bleiben gesperrt, bis deren tatsächlicher originaler Kontakt, aktuelle vollständige Source-/Scene-/Ray-/Launch-/Due-Proof und der vorhandene Marker-/Queue-Owner angebunden sind (keine lokale Fern-Fallback-Szene).
5. E250 echte zwei-PC-/Render-/Input-/Audio-/Performance-/Save-/Rejoin-Abnahme ruhiges und bewegtes Gelände, Baum-/Hüttenrand, Dach/Laub, falsche/fehlende/veraltete Originalquelle, LOD/Seams, authentifizierte Quellenfront und kein Pay-/Mark-Replay; kein neuer native PASS in diesem Block. Keine Spielstandsmigration.

**Keine Registrierung oder Aktivierung** in der nativen Bridge, kein State, kein Save-/Wire-/Routing-/Terrain-Code verändert. Dieser Code besitzt bewusst keine Methode, die ein `GroundContact`, eine vermeintlich freie Szene oder einen CanonicalPulse erteilt. Sein Wert ist die später verwendbare tatsächliche vollständige statische Originalnatur-Quellmessung; alle übrigen physischen und optischen Nachweise bleiben ausdrücklich offen.

## Originale bewegte Geometrie und Strukturen (Quellstand)

`global_peer_open_ground.rs` misst zusätzlich zum statischen Restmesh
die konservative Hülle um **alle tatsächlichen Original-Drehpunkte** in
der importierten Scene0-Hierarchie. Pro Knoten werden die realen lokalen
Translationen/Skalen und endlichen (nahe Einheits-)Quaternionen geprüft.
Die obere Norm propagiert echte Translationen und den größten
Skalenfaktor der Kette; damit bleibt jede beliebige Rotation um diese
echten festen Pivots eingeschlossen, auch verschachtelte
Original-Stoffsegmente. Nach außen gerundete Normen, relative numerische
Hierarchiesicherheit und ein harter Quell-/Tiefen-/Extent-Budget begrenzen
die Abfrage. Keine kopierten Vertex-/Dreieckslisten, keine erfundenen
Baumradien und keine zweite Render-Instanz.

- Die aktuelle native Windbewegung, Original-Blattrig, sämtliche
  aktuellen LODs, maximale originale Schneekappe einschließlich
  Refinement/Retraction und alle gemessenen HD-Eiszapfenslots sind in
  der vollen Naturquellhülle enthalten. Die tatsächliche Cap-Style-
  Tiefe wird aus dem bestehenden Cap-Rezept gelesen; Eiszapfen verwenden
  gemessene Slot-Zentren/Radien und die echte maximale Längenformel.
  Keine lokale „gerade nicht sichtbar“-Abkürzung, kein angenommener
  vollständig abgetauter Baum.
- Die neue `global_peer_structure_envelopes.rs` bindet exakt 48
  kanonische Dorf-Originale (acht tatsächlich eingesetzte Gebäudemodelle,
  pro Modell drei Basis- und drei Frost-LODs) plus die originale
  normale Basis an die tatsächlichen Git-Blob-OIDs und Bytegrößen aus
  Stand `fceb77944c69112cbd0a5e858624a7460fbd9545`. Der bestehende
  `VerifiedPinnedAsset` prüft je Original vor dessen tatsächlicher
  Scene0-Anforderung den vollständigen Inhalt, danach Pfad, AssetId,
  importierte Nodes/Meshes und unveränderte Quellstempel. Ein unvollständiger
  oder geänderter Satz ergibt keine veröffentlichte Hülle. Keine
  Manifest-Ersatzbehauptung und keine zusätzlichen Modelle/Dateikopien.
- Die echte Frostdeformation schiebt Y im originalen Vorfahren-Chart
  zu Null oder zum begrenzten Original-Stützdatenbereich
  (maximal 1.5 + .02 m im tatsächlichen Dach-Plane-Rezept); die Hülle
  berücksichtigt den größtmöglichen tatsächlichen Vorfahrenskalierungsfaktor.
  Rückzug des originalen Eiszapfens zu Y=0 ist ebenfalls enthalten.
  Alle Basis- und Frost-Vertices/LOD-Retains sind eingeschlossen. Die
  tatsächlichen `SupportedBuilding.approach`-Cuboid-Ecken erhöhen die
  platzierte Hülle separat; nur der exakte gewählte normale Base-Plan
  darf die original gemessene Basis/Rampe im Body-Space positionieren.
- Acht konkrete überprüfte native Motion-/Frost-/Cosmetic-Kernel und
  fünf echte Original-Asset-/Platzierungs-/Support-Rezepte sind
  für diese neue vorbereitete Fähigkeit mit normalisiertem Quellhash
  gebunden; Änderungen erfordern eine erneute Geometriemaß-Prüfung.
  Die Quellprüfung läuft einmal über den kompilierten Text. Neue explizite
  Profilbytes können diese Motion- und Inventaridentität nutzen, ohne
  die bisherigen Profile/Spielstandbytes anzufassen.

**Weiterhin keine Strahlfreigabe.** Die Hüllen gelten ausschließlich
für die tatsächlich vorhandene feste Transform-Kernbewegung (belegte
Original-Rigrotationen ohne beliebige Translation/Skala), den
konkreten Frost-/Cap-/Ice-Kernel und die nachweislich kontaktfreien
rein kosmetischen Bewegungen. Die geladenen Originalmodelle haben
auch authored Clips; der Quellread weist vorhandene AnimationPlayer
aus und verwirft bereits im Quellgraph aktive Clips.
Skinning/Morph-Meshes werden abgelehnt. Die spätere aktuelle ausgewählte
Native-Scene-Leseschranke muss sicherstellen, dass kein unbegrenzter
authored Clip oder nicht registrierter Transform aktiv ist und dass
reine Smoke-Kosmetik tatsächlich weiterhin vom Kontakt ausgeschlossen
bleibt. Es genügt nicht, dass die Datei oder das Modell geladen ist.

Die spätere Patch-Quelle muss die vollständige Anzahl deterministischer
Naturanker inklusive aller niedrigen Pflanzen und Gesteine, alle
potenziell benachbarten Original-Dorf-/Base-Platzierungen einschließlich
Supportstufen, tatsächliche andere Körper und ggf. bezahlte Topologie
sowie die aktuelle kanonische Pose/Frost-/Mark-/Quellfrontier prüfen.
Jede Überschneidung, unvollständige Quelle, unbekannte Bewegung,
Budgetüberschreitung oder fehlende Leseschranke ist **unverfügbar**,
kein behauptetes Hindernis und keine Freigabe. Erst ein vollständig
freier authentifizierter Direktstrahl auf wirklichen kanonischen
Schneeboden darf später denselben vorhandenen Router/Raster-/Ledgerweg
verwenden. Objekt- und verzögerte Effekte bleiben separat gesperrt.
Keine Native-Registrierung, keine Profilumschaltung, keine
Spielstandsmigration, keine Tests/Kompilation/Native-Lauf ausgeführt.

## Kanonischer Body-Space-Korridor (Quellstand)

`global_peer_open_ground_patch.rs` ergänzt eine eigenständige
**unverbindliche Terrain-Positive-Leseprüfung** für die tatsächlich
authentifizierte Host-Position des Gasts. Noch keine produktive
Strahl- oder Heat-Freigabe.

1. `OriginalWorldStructureBuilder` prüft denselben echten ausgewählten
   originalen HD-Netzwerk-Host, Original-Base-Plan, Terrain-/Layout-Arcs
   und Quellprofil. Die vorhandenen kanonischen Platzierungen werden
   inkrementell berechnet: je Aufruf ein echtes `place_village` plus
   die unveränderte `SupportedBuilding::new`-Stützkonstruktion (wie in
   `WorldSupport::load`), inklusive realer Fundamentanhebung und
   Zugangsstufen. Alle gültigen, auch tatsächlich leeren Dörfer müssen
   berücksichtigt sein. Maximal 128 Dörfer × 4 Gebäude + Original-Base,
   nur kleine statische Body-Space-Metadaten. Keine Dorf-Neuberechnung
   je Strahl, keine Ersatzwelt oder zweite Kollisionsregistrierung.
   Vor Verwendung wird die vollständige gepinnte Strukturquellenhälle
   und die tatsächlich verwendete Familienmetadatenmenge erneut
   gegen den aktuellen Index abgeglichen.
2. `OriginalPeerOpticalPatch::prepare` benötigt die echte aktuelle
   Host-`GlobalPeerMovement` und die dazu gebundene verifizierte
   `GlobalPeerSupport`. `camera_for_aim` und deren erneute Validierung
   liefern nur die akzeptierte **post-peer** Kamera, keine Guest-
   Eingabeposition. Der Host-/Peer-Tick, Eingangs-/Simulationsfrontier,
   Frost-Source, ObjectMarkStamp, vorhandene WorldTime und aktuelle
   echte authentifizierte V9-Direktwaffenauswahl/-Pulse sind exakt
   gepaart. Für diese erste zukünftige Teilstrecke weder unnegotiated
   Hauch-Fallback noch konfigurierte/verzögerte Effekte. Die getypte
   aktuelle Original-HD-Owner-Auswahl muss tatsächlich frei von
   Fleet, Industrie, Station/Storage/Jetpack sein; ein fehlendes
   Renderentity ist keine Topologie-Abwesenheitsbehauptung.
3. Der vollständige mögliche Kamera-/Steh-/Körper-Korridor bestimmt aus
   der realen minimalen Terrainradiusgrenze, dem tatsächlich möglichen
   Direkt-Reach und der verifizierten größten dynamischen
   Original-Pflanzenhülle einen konservativen sphärischen Winkelbereich.
   Das ihn vollständig enthaltende gnomonische Chart-Quadrat wird von
   der vorhandenen exakten `project_vegetation_only`-Zellenauswahl
   abgetastet. 128 Quellzellen / 2048 Anker, kein abgeschnittener
   Trefferprefix. Jeder wirkliche kanonische Anker aller Vegetationsarten
   wird mit demselben `DecorBodyPose::plant` und tatsächlicher
   Original-Familie/Skalierung umhüllt, alle LODs, volle Kappen/Eis und
   alle möglichen überprüften festen Pivots. Dazu werden alle
   tatsächlichen Struktursphären und die reale andere physische
   Host-Kapsel konservativ abgefragt. Die Patch-Leseprüfung borgt die
   aktuellen tatsächlichen Besitzer; sie ist kein wiederverwendbarer
   alter Generationstoken.
4. Eine erweiterte Steh-Reichweite kommt nur aus der bestehenden
   `standing_scene_eye_height`-/`standing_ground_reach`-Funktion,
   falls wirklicher gestützter Fuß und konservativ freies stehendes
   Körpervolumen belegt sind. Die vorhandene kanonische
   `first_ground_contact`-Funktion berechnet den tatsächlichen ersten
   Bodenübergang auf genau dem vorhandenen FrostSurface; erforderlich
   sind echter positiver Frost, gültiger trockener Untergrund und
   tatsächliche Reichweite. Prüfung der gesamten geschlossenen Strecke
   Kamera→gemessener Bodenkontakt plus konservative Abstandstoleranz:
   Jede mögliche Original-Kollision/Quelle/andere Körperüberlappung
   bleibt „unverfügbar“, keine behauptete Objekt-/Blocker-/Miss-
   Kontaktposition. Der Radius ist nur ein Ausschlussvolumen,
   niemals ein Collider oder zusätzlicher Heat-Reach.

`PositiveTerrainCorridorRead` ist absichtlich nur ein geborgtes
konditionales Source-Readback (Bindings/Pose/Source/Marks/WorldTime/
Equipment/Pulse/Kontakt); kein `RoutedHeatContact`, kein Pulsverbrauch,
kein Wallet-/Schmelz-/Wire-/Save-Zugriff. Die reale aktuelle native
Registrierung des Original-Banks, unveränderte asset events,
zugelassene Original-Rigbewegung ohne unbegrenzte authored Clips,
keine unbekannten bewegten/erzeugten Kontaktgeometrien, tatsächliche
andere Actor-/Held-Art-Kontaktregistrierung und neue exakt ausgewählte
optische Profilidentität müssen separat die aktuellen Hüllannahmen
bestätigen. Der reale Router muss denselben kanonischen Boden vor
dem **einzigen** vorhandenen Verbrauch/Rezeptbeleg nochmals auflösen.
Bis dahin bleibt sämtliche Fernwärme deaktiviert; keine falsche
Sicht-/Objekt-/Konfigurationsfreigabe. Kein Native-Modul angebunden,
keine bestehenden Profil-/Spielstandbytes geändert, keine Migration,
keine Tests, Kompilation oder Native-Abnahme ausgeführt.
