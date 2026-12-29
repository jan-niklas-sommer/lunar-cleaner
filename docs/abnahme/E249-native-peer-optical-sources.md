# E249 originaler nativer Fern-Optik-Quellenworker

## Umfang / keine Aktivierung

`examples/support/forest_session_peer_optical_sources.rs` ist ein
isolierter, explizit später installierbarer Quellworker. Es wird in
diesem Paket **kein** bestehender Native-Einstieg geändert, kein neuer
Standard gesetzt und kein Strahl/Tool/Wallet/Netzwerk verarbeitet.
Der vorhandene HD-V16-Netzwerk-Host bleibt bei der bisherigen
Fernwärmesperre. Die neue Capability muss erst separat durchgehend
ausgewählt/identifiziert und mit dem kanonischen Router verbunden werden.

## Reale inkrementelle Quellen

- Ausschließlich der echte derzeit ausgewählte originale HD-Host
  mit aktiviertem unabhängigem Remote-Bewegungsweg, exakt
  ausgewählter Welt, Original-Base-Plan, HD-Bank und tatsächlichem
  authentifizierten Remote-Motion-Read darf den Worker vorbereiten.
  Kein Startlast-Import aller Modelle vor Ankunft eines Partners.
  Bei fehlender tatsächlicher aktueller Lesefreigabe bleibt er wartend.
- `FrameCount` begrenzt auf eine tatsächliche vorbereitende Operation
  je sichtbarem Frame: Original-Natur-Scene0 (132) bzw. gepinnte
  Original-Struktur-Scene0 (49) anfordern, auf die real fertig geladenen
  Abhängigkeiten warten oder genau diese eine Quelle verifizieren.
  Der Struktur-Builder prüft die tatsächlichen Original-Blobbytes
  bereits vor der jeweiligen Anforderung. Die ausgewählte HD-Bank
  prüft das tatsächliche Original-Natur-Asset. Fehler der realen
  Root-/rekursiven Asset-Abhängigkeiten werden sichtbar, nicht als
  fertige Originalgeometrie ausgegeben.
- Es wird nur der bestehende AssetServer benutzt. Keine zusätzliche
  WorldScene gespawnt, kein zweiter Renderweg und kein 181-Handles-
  Vollcache. Nach Erfassung lässt der Worker nur seinen eigenen
  einen starken Scene0-Handle los. Die bisherigen Native-Assets und
  ihre tatsächlich vorhandenen Handle-Eigentümer bleiben unberührt.
- Pro echter importierter WorldAsset-Quellhierarchie werden alle
  tatsächlichen Mesh-/Primitiv- und Material-Assetpfade, realen
  StandardMaterial-Objekte inklusive sämtlicher von
  `VisitAssetDependencies` gelieferten Image-Abhängigkeiten,
  Root/AssetServer-Identität und fertig geladene Abhängigkeiten
  verifiziert (Knoten/Primitiv/Dependency/ID-Budgets). Eingebettete
  Images müssen auf die konkrete gepinnte GLB-Quelle zeigen.
  Externe tatsächliche lokale Imagepfade müssen innerhalb desselben
  kanonischen Assetroots liegen; reguläre Datei-, Größen- und
  Änderungsstempel werden erfasst. Originale Materialalphas können
  niemals aus der konservativen Original-Geometriehülle einen freien
  Strahl ableiten. Unbekannte Source-/Material-/Animationseigenschaften
  verweigern die Erfassung.
- Erst nach vollständigem Originalquellensatz werden die bereits
  vorhandenen verifizierten Natur- und Struktur-Hüllenindizes
  veröffentlicht. Anschließend wird die kanonische vollständige
  Strukturplatzierung (ein tatsächliches Dorf je Prepare-Aufruf)
  aus den schon bestehenden Regeln aufgebaut. Alle tatsächlichen
  Original-Dependency-Stempel werden vor vollständiger
  Quellenveröffentlichung nochmals überprüft. Im fertigen
  Assetzustand wird keine erneute Original-Quellscan-Kaskade
  gestartet.

## Quell- und aktuelle Szenen-Leseschranke

Begrenzte echte `AssetEvent<WorldAsset/Mesh/StandardMaterial/Image>`
werden in PreUpdate verarbeitet. Änderung eines verifizierten
Originalpfades/-assets oder eines echten gemerkten Dependency-Assets
entzieht die Quellenfreigabe; vorhandene Hüllenindizes werden
invalidiert. Der natürliche Unload des bereits erfassten losgelassenen
Worker-Handles ist dagegen kein neues verändertes Original.
Removal des noch gehaltenen tatsächlich ausstehenden Scene0-Handles
ist ein Fehler. Event-Überlauf verweigert die Freigabe. Die
tatsächliche kumulative Eventfrontier muss bei einem Lease-Read seit
dem Watcher unverändert sein; nachträglich eingetroffene Events
werden nicht übergangen. Geänderte Originale erfordern einen
frischen verifizierten Quelllauf, nicht stilles Hot-Reload.
Sitzungswechsel räumt ausschließlich die vom Worker publizierten
Indexressourcen auf; kein fremder Original-Owner wird ausgetauscht.

`current(world)` ist nur eine später vor dem tatsächlichen
Native-Dispatch aufrufbare Leseschranke. Sie verlangt den genauen
aktuellen Worker-Lifetime-/Eventstand, Originalbank/World-/Plan,
History-/Snow-/ObjectScene-/WorldTime-Stand und den real vorhandenen
`HdRemoteMotionFrontier` samt echtem passenden
`AuthenticatedOwnerTreeRead`. Die bisherige aktuelle eigene
Körper-/Original-Basis-/Decor-Readiness muss ebenfalls vorliegen.
Ein begrenzter tatsächlicher Live-Kontaktquellen-Read erkennt:

- exakt aktuelle Original-Decor-Resident/Scene0/LOD/Root und
  kanonische `DecorBodyPose` samt propagiertem Transform;
- echte vorhandene Vegetationsfrost-Anheftung an die richtige
  aktuelle Source-Scene und dieselbe Frame-/Root-Identität;
- Original-Gebäude-Basis-/Frostquelle bzw. die bereits bestehende
  echte abgeleitete BuildingShell-Deformation mit Original-RestMap;
- echte generierte Zugangsstufen, deren begrenzte tatsächliche
  Mesh-Vertexbounds im Ursprungschart zur selben kanonischen
  Supportstufe passen, und die eindeutige aktuelle Original-Base;
- tatsächlich sichtbare aktuelle Kontakt-Meshes/Materialien/
  geladenen Imageabhängigkeiten und korrekten realen Kontakttoken.

Ein aktiver authored Clip innerhalb eines Original-Scene-Owners,
unbekannter sichtbarer Kontakt, fehlende Hierarchie-/Material-/
Framezuordnung oder überschrittenes Readbudget verweigert
diese Leseschranke. Kein erneuter Original-GLB-/Datei-/Vertexscan
pro Strahl; nur kleine tatsächliche generierte Stufen werden
im aktuellen Topologie-Read geometrisch geprüft.
Die private `NativePeerOpticalSourceLease` trägt die überprüfte
Vor-Dispatch-Quell-/Native-/Peer-Motion-Frontier; die skalare
`matches_before_dispatch`-Prüfung verwirft Änderungen der
Generation, aktuellen Rolle, tatsächlichen World-/Peer-/Marks-/
WorldTime- oder Eventfrontier. Die Lease ist **kein** post-Physics
Kamerabeleg oder Sicht-/Pulsbeweis.

## Tatsächlich integrierte Eishaut (Main 8befbd0f)

Die neue Eishaut ist im nativen Renderbetrieb **standardmäßig aktiv**:
`MaterialReview` installiert die gemeinsame `IcePalette` im RenderApp,
`native_object_scene` → `GlobalBuildingFrostDeform::sync` erzeugt die
originalgebundene Hülle. `FOREST_ICE_*` sind separate Review-/Benchmarkpfade,
kein allgemeiner Ein-Schalter. Die bisherige statische Kappen-/Zapfengrenze
reicht dafür nicht; die bisherigen festgeschriebenen Bewegungsquellen hätten
zu Recht die neue Geometrie verweigert.

Die revidierte, zusätzliche optische Rezeptidentität v2 bindet die real
geänderten `global_building_frost_deform`-/`global_decor_render`-Quellen
und die tatsächlichen Eishaut-, Kontakt-, Exterior-, Material- und
Settings-Kernel. Alle anderen zuvor gebundenen Quellhashes sind unverändert.
Die neue Geometrie entsteht aus originalen Root-Space-Dreiecken;
Weld/konvexer Kantenbeschnitt, Rücklauf an der Kante, Midpoint-Unterteilung,
Normallift und markenbestätigte 0..1-Retraktion bleiben in der vollständigen
Originalhülle zuzüglich der tatsächlich validierten Obergrenze von 0,1 m
unskalierter Hautdicke. Das tatsächliche Profil liegt bei 0,034/0,055/0,038 m
(Baum/Fels/Haus); die obere Schranke gilt unabhängig von momentanen Marken.
Natur verwendet denselben echten Root-Maßstab, Häuser den unveränderten
starren Meterchart; die Normal-Base erhält keine zusätzliche Eishaut.
Die alten Dach-/Deposit-/Eiszapfen-Deformationsgrenzen bleiben erhalten
(identischer validierter kleinräumiger Y-Datum für neue Deposit-Stücke).
Keine räumliche Freigabe wird aus Materialtransparenz oder entferntem
Schnee abgeleitet.

`optical_ice_read` liest ausschließlich den bereits vorhandenen privaten
Coating-Owner: echte aktuelle ID/Original-Hauptszene/gepaarte Frostszene,
echte bestätigte Markengeneration/Frame, exakt ausgegebene Meshhandles und
bereits berechnete Bounds, Kontakt-Token nur am Near-Pass, zweiter reiner
Render-Pass mit demselben Mesh/Root-Pose, beide gültigen tatsächlichen
Material-/Range-Leases sowie aktuelle Deformationsmarker. Der native
Quellen-Read prüft diese Paare zusätzlich gegen die eigene kanonische
Originalplatzierung und die vollständig erfassten Originalquellen. Fremde
sichtbare IceMaterial-Meshes, fehlende Palette/Shader/Quelle, geänderte
Qualitäts-/Material-/Thickness-Terme zwischen Lease und Dispatch oder
fehlende tatsächliche Kooperation von Herkunft und Marken geben keine
optische Freigabe. Kein neuer Vertexscan pro Strahl, keine zweiten
Eisschalen, keine neuen Balancewerte und keine Freigabe der entfernten
Objekt-/Konfigurations-/Shop-Route.

## Verbleibende echte Freigabe

Der tatsächliche zukünftige Remote-Optik-Pfad muss die explizite
zusätzliche Profil-/Quellenidentität, diese aktuelle Quellleseschranke,
den tatsächlich **nach der Peer-Bewegung** erzeugten
`OriginalPeerOpticalPatch`/positiven konservativen Terrainschnitt,
die aktuelle erlaubte Original-Hüllenbewegung und tatsächliche
Actor-/Held-Art-Kontaktregistrierung gemeinsam prüfen, dann dieselbe
kanonische GroundContact-/Router-/Ledger-Mutation verwenden.
Keine unbekannte Quelle als freier Strahl, keine geratenen
Objekt-/Miss-/Konfigurations-Effekte, keine Freigabe von Fern-Shop,
keine Spielstandsmigration. Alle echten Native-/Zwei-Rechner-/
Asset-/Performance-/Bildnachweise bleiben bei E250/Kernteam.
Keine Tests, keine Kompilation, keine Original-Imports und keine
Native-Läufe in diesem Quellpaket ausgeführt.
