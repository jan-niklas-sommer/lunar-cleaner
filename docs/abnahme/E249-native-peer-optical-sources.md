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
