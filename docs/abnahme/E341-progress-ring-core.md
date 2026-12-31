# E341 — kreisförmiger Ladefortschritt am Winterwald

## Umsetzung (Kernteam)

Ausgangsstand `ae0df859`, freigegebene Winterwald-Miniatur `dbcee9e4`,
Git-Blob `75e333c2e0b14b6001a6de6f767ea1f35df34964`. Die GLB, die 16-Sekunden-
Drehung, separate 448px-Kamera und die Bildposition (208,125; 184×184 UI-Pixel)
bleiben unverändert. Der Ring liegt transparent in derselben quadratischen
Bildfläche und enthält keine neue Modellgeometrie. So bleibt die bestehende
vertikale Hierarchie der Feldbuchseite (Text ab y=310) erhalten.

- Beginn bei 12 Uhr, im Uhrzeigersinn bis zum tatsächlich bestätigten Anteil.
  Kontinuierliche Farbfolge Eisblau → gedecktes Rot → warmes Orange mit dunkler,
  subtil abgesetzter Spur und radialer Kantenglättung. Vollständig bestätigt:
  geschlossener Ring. Keine künstliche Prozentzahl und kein Ladetimer.
- Ausschließlich die vorhandenen sechs `LoadingScreen.gates.ordered()`-Flags
  bestimmen das Höchstziel; die Reihenfolge/Gate-Logik des Eigentümers bleibt
  unverändert. Sechs vorgerasterte Zwischenstufen pro bestätigtem Gate glätten
  allein die Darstellung. Rücknahme, neue Epoch, Fehler, Ruhemodus und 100 %
  folgen sofort der autoritativen Begrenzung; keine verzögerte Weiterführung
  nach einer Rücknahme, kein Aufholen durch einen langen blockierten Frame.
- Der unveränderliche 2240×1920-sRGB-Atlas umfasst 37 Zustände mit 320×320 px
  (17.20 MB RGBA8 einmalig, inklusive leerer Fächer). Nur der Bildausschnitt
  wechselt bei einem Zustandswechsel; keine pro Frame angelegte Textur und kein
  laufender Pixelupload. Linearer Sampler unabhängig von der Spieltexturwahl.
  Beibehaltung der alten Ladeblende über `LoadingArt`, des Welt- und UI-Kamera-
  Layerings, der Bedienblockade, Fehlertexte und des Zurück-Buttons.
- Der vorhandene gerade Balken bleibt echter Fallback: nur wenn sowohl das
  aktuelle Winterwald-Mesh als auch der Ring im UI verfügbar sind, wird sein
  Track über die vorhandene `Meter`-Kindrelation ausgeblendet. Beim fehlenden
  Mesh erscheinen wieder das alte Logo und der gerade Balken; beim fehlenden
  Ring bleiben Planet und gerader Balken sichtbar. Kein Eingriff in `loading.rs`,
  Weltbereitschaft, Ladezeitgrenzen, Render-Receipt oder Koop.

## Prüfergebnisse

- **3/3 direkte reine Rust-Tests bestanden (0.02 s, einzelner Thread):** echte
  Raster-/Gatefunktionen aus `planet.rs` mit vorhandenem Bevy-Math 0.20.1;
  Uhrzeigersinn, transparente Mitte und Außenkante, vollständiger Atlas ohne
  überlappende Ausschnitte, tatsächlicher Zieldeckel, Rücknahme, Epochenwechsel,
  Ruhemodus und nicht-finite Zeitdifferenz. Kein Cargo- oder GPU-Lauf.
- Die vollständige geänderte `planet.rs` inklusive Systemsignaturen,
  Atlas-/ImageNode-API und zusätzlichem headless ECS-Fallbacktest mit dem
  vorhandenen Bevy-0.20.1-Metadata-Cache typgeprüft (`rustc --test --emit metadata`,
  Exit 0, schmaler Parent-Vertragsadapter). Der Fallbacktest ist bewusst noch
  **nicht ausgeführt**, weil der Kernteam-Build parallel läuft. Rustfmt und
  `git diff --check` sauber. Keine behauptete native/visuelle Abnahme.
- Quellvergleich: genehmigte GLB aus `dbcee9e4` ist bitidentisch im Ausgangsstand;
  sie ist nicht Teil dieses Feature-Diffs.

## Restnachweis E341 / E250

Im gemeinsamen nativen Build die tatsächlichen Schritte 0, mindestens zwei
Zwischenstände und 6/6 vor Reveal bei 720p, 1080p und Ultrawide aufnehmen,
auch Neu/Weiter/Koop-Split sowie Fehler/Zurück und Ruhemodus prüfen. Sichtprüfung
auf Text-/Globusüberlappung, Farben, gleichmäßig geschlossene Ringkante,
segmentfreie Darstellung und sichtbaren Rückfall auf Logo/Balken bei fehlendem
GLB. Headless ECS-Fallbacktest im gemeinsamen Rust-Testlauf ausführen. Echte
Ladezeit und Frame-Thread-Responsivität bleiben getrennte technische Gates;
dieser Ring ändert diese nicht und gibt E341/E250 nicht selbst frei.

## Genuine final artwork and ring native proof, 22:37 CET

Build `5bc63f4fefb304e361173fb5179b993d65038e4a`, exact normal Opt2 Exit0 after 412.802s, EXE SHA256 `88bab877e8cac0dd9d8fdb52fb9bb22edb964b562d692ed2684a6979bc580353`. User-approved artwork Git commit `dbcee9e4c3d7445f9a109d4312567e043649a58a`, original blob `75e333c2e0b14b6001a6de6f767ea1f35df34964`, separate verified final QA-only manifest `2d0e6b0bac5845358bb4bed0f6c8d269e6253b23ea0a8931123f4b3e73d7f0c0`, 985 source files / 987 actual package files. Explicitly not canonical shipping package approval.

Actual Medium fresh native proof Exit0, elapsed7372ms, total launcher27.331s, profile6d4b2a71916c1edf, genuine opaque cover receipt, current local spawn render assets, verified partial/complete reveal and three stable frames all true, no save or paid Fleet assertion. Actual native two unedited screenshots `loading-final-01.png` (1280x800 SHA256 `2e714139ffcc7aee8c7f86577dbd7e0ccf267a56903524a2bb533b5766ded8a1`) and `loading-final-02.png` (1280x800 SHA256 `2648eac8b1ca942f577053f7849a288ac9cab0cc81703bd792af72d8105125d2`) captured from game during opaque cover; visually inspected, empty dark ring and completed clockwise color gradient, changed globe orientation, no duplicate horizontal meter, correct ready text. Both delivered to user. Evidence log `E341-final-globe-5bc63f4f-medium-native.log`. No manual loading time inflation or fabricated visuals.

Same exact build opened at user's request as separate interactive Medium private 500k preview without autoproof or auto-exit, actual responsive window verified PID27752. This is a preview, not a full release gate; final Small/Large art+async retest, paid/Fleet/save/Koop/audio and matched road async diagnostic remain pending. Do not disturb live user preview with additional native GPU runs.

## Nutzer-Playtest: saisonaler Vollbild-Umbau (ersetzt die obige Bildgestaltung)

Ausgang `65db0687`, nach dem gesehenen Ladebildschirm. Nur der Ladeschirm
wird umgestaltet: bestehender dunkel-teal Vollbild-Backdrop bleibt, das
Pergamentbild des Lade-Sheets wird bei echtem Planet + Ring transparent.
Das 600×704-Sheet bleibt als unsichtbarer responsiver Koordinatenrahmen der
vorhandenen Skalierungslogik. Mittiger Planet 440 statt 184 UI-px, Ring
494 UI-px; Überschrift/Hinweis zentriert darunter, gut lesbare helle
Feldbuch-Typografie, schlichter dunkel-teal umrandeter Zurück-Button statt
Pergamentbutton. Bei Ausfall des Planeten beziehungsweise Ring-Assets wird
das bestehende Bild-/Balken-Fallback samt exakt gespeicherter Original-Node-
Geometrie, Ausrichtung, Schriftgröße und Buttonstil wiederhergestellt.
Normale Menüs/Feldbuch unverändert; `loading.rs`, Art und GLB unangetastet.
Die bestehende transparente Portraitkamera bleibt unverändert ausgerichtet,
16-s-Rotation und Ruhemodus erhalten; Renderziel nun 768 statt 448 px.

Der Ring verläuft weiter wirklich im Uhrzeigersinn ab 12 Uhr: dunkles Eisblau
mit sechsstrahligen Kristallen, frisches Grün mit Halmen unten, Blattgold und
Braun im Herbstbogen, rot-orange Flammenakzente vor dem oberen Abschluss.
Der letzte Bogen liegt geometrisch links oben, damit die explizite Uhrzeiger-
richtung erhalten bleibt. Auf dem noch unbestätigten Bogen nur dunkle neutrale
Gravur; keine vorgetäuschte saisonale Füllung. Bestehende echte Gate-Deckelung,
Rollback, Epoch, Fehler-/Fade-/Ruhelogik wie oben. Neuer einmaliger 3136×2688
RGBA8-Atlas mit 37 antialiasierten 448×448-Zuständen (33.72 MB statt 17.20 MB);
keine laufenden Texturupdates, kein zweiter Welt-/Render-Owner.

**Unabhängiger echter GLB-Messbeleg:** Git-Blob der unveränderten `dbcee9e4`
Miniatur `75e333c2e0b14b6001a6de6f767ea1f35df34964`; alle 169.703 POSITION-
Vertizes aus dem Binär-Accessor gelesen, maximale radiale Ausdehnung
1.625341381964953 m. Konservative perspektivische Sphärenprojektion bei
Originalkamera (Distanz 6.221334262 m, FOV .56): höchstens 0.941222204 des
Portrait-Radius, somit maximal 207.07 UI-px gegenüber Ring-Innengrenze
213.92 UI-px (mindestens 6.8 px Abstand unter jeder Drehung). 494px-Ring
passt in die vorherige responsive Sheet-Skalierung und endet oberhalb der
Überschrift; 768px-Renderziel für die größere Miniatur.

**5/5 reine native Rust-Quelltests PASS (0.06 s)**: echte unveränderte
Gate-Zustandsmaschine, Saisonfarben und Uhrzeigersinn, Motive nur auf
bestätigter Füllung farbig, alle Atlasrahmen/Transparenz, konservative
geometrische Ring-/Globusfreiräume. Finaler Bevy-0.20.1-Metadata-Typcheck inkl.
ECS-Fallbacktests PASS, `rustfmt`/`git diff --check` sauber. Headless ECS-
Testausführung und echte neue Bildschirmbilder (720/800/1080, lange
Fehlermeldung/Zurück, reduzierte Bewegung, verschiedene Gate-Anteile) sind
weiter gemeinsame Restnachweise; nicht als bereits visuell abgenommen behandeln.

## Revised larger seasonal loading cover actual native result, 22:55 CET

Exact source `890c07a04ba400c62b43fe4b7a91f52abcbdfc9f`, Opt2 diagnostic feature build Exit0 after 410.986s, EXE SHA256 `af32e9a305cc617e9b03f7953bca2114329cc67fcebcb604c2d44ec635ea5bfc`, final dbcee stage same audited 985 original source rows. Actual Medium fresh native proof Exit0, elapsed8097ms total28.567s, profile6d4b2a71916c1edf, actual opaque cover submitted/current spawn assets/reveal verified all true and 3 stable frames. Two real 1280x800 native screenshots visually inspected show large dark fullscreen globe, seasonal dark/colored ring, real rotation, normal in-game Fieldbook unmodified. User received both pictures and requested refinement (actual icicles/grass/drifting leaves outside arc, open 30-degree top gap, rounded ends); separate next candidate. No newly created save or paid Fleet assertion in this run. Evidence `E341-seasonal-globe-890c07a0-medium-native.log`.

## Zweites Nutzerfeedback — offener organischer Jahreszeitenbogen

Ausgang `890c07a04ba400c62b43fe4b7a91f52abcbdfc9f` (tatsächlicher saisonaler
Ladeschirm). Die 494px-Ring-/440px-Globus-/768px-Renderziel-Gestaltung sowie
Original-GLB, Kamera, Blickrichtung, Feldbuch-Fallback, Fade und Lade-Gates
bleiben unverändert. Nur der Ladeschirm erhält diese Änderung.

- Offener 330°-Bogen, Beginn der tatsächlichen gefüllten Winkelausdehnung bei
  15° im Uhrzeigersinn ab 12 Uhr, Ende bei 345°, 30° tatsächliche Lücke oben.
  Runde Endkappen der Spur und des laufenden Fortschritts. Die Kappenmittelpunkte
  liegen um `asin(13/207)` nach innen versetzt, sodass auch die runde Außenform
  die bestätigte Winkelgrenze nicht überschreitet (ausgenommen Pixel-AA).
  Ungefüllt bleibt die Spur dunkel; 6/6 bestätigt den vollständigen offenen
  Bogen. Kein Timer und keine erfundenen Prozentzahlen.
- Keine auf die Ringoberfläche gemalten Jahreszeiten-Icons mehr. Separate
  schattierte und antialiasierte Alpha-Silhouetten werden als Vordergrund-
  Geometrie im bestehenden UI platziert: unregelmäßig lange blau-weiße
  facettierte Eiszapfen mit kleinen tatsächlichen Frostkristall-Ausläufern am
  Schneerand, unten geschichtete verschieden hohe und gebogene Grashalme
  mit dunklen Wurzeln und hellen Spitzen, links oben ockerfarbene Blätter mit
  sichtbarer Mittelrippe und Seitenadern. Die Dekorationen wurzeln an der
  realen Bogenposition, ragen daraus hervor und werden erst nach dem
  tatsächlich dargestellten bestätigten Bogenabschnitt sichtbar.
- Gras wächst anhand des bestätigten Fortschritts (nicht Zeit), seine Wurzel
  bleibt am Ring. Herbstblätter schweben/rotieren in kleinen begrenzten
  UiTransform-Bewegungen; keine neuen Partikel/Renderer. Bei Ruhemodus
  statisch, bei neuer Epoch zurückgesetzt, zeitliche Dekobewegung nur in
  `Building`; bei Gate-Rücknahme verschwinden unbestätigte Elemente sofort.
  Elterneigene Ladeopacity wird auch auf alle neuen Dekorationen angewendet.
  Drei einmalig erzeugte 80×80-RGBA8-Sprites (=76.8 kB) und bestehender
  unveränderlicher Zustandsatlas; keine pro Frame angelegte Textur.

**Prüfungen:** 5/5 direkte isolierte Rust-Quelltests PASS (0.10 s), darunter
exakter 30°-Spalt, gerundete Grenzen ohne vorgetäuschte Winkelfüllung, echte
Gate-Rücknahme, unterschiedliche getrennte Alpha-Silhouetten und deren
Freischaltwinkel, bestehender GLB-Freiraum sowie Atlasrahmen/Transparenz.
Bevy-0.20.1-Metadata-Typcheck der vollständigen tatsächlichen UI-Systeme und
ECS-Testsignaturen PASS; Rustfmt und Git-Diff-Prüfung. Keine Cargo-/GPU-
Ausführung durch dieses Arbeitspaket. Native finale Sichtprüfung/Animation
und Fallbackprüfung im gemeinsamen Kernteam-Build ausdrücklich offen.

## Dritter Art-Direction-Pass nach echtem 35c2748c-Sichtbild

Referenz: `loading-final-02.png` aus der nativen Medium-Probe
`autostart-organic-art-v2-medium-35c2748c-20261231-231046596` (wirklich
angesehen). Dort sind 30°-Öffnung, Rundkappen und großer Planet bereits gut;
Eiszapfen und Gras saßen aber sichtbar in der Mitte des Rings. Dieser Pass
korrigiert ausschließlich die Ladebild-Komposition, keine normale UI,
Weltbereitschaft oder Modelländerung.

- **Schneekappe:** eigenständiger, kleiner 10-Frame-Atlas (1280×512 RGBA8,
  2.62 MB einmalig) in exakt denselben ursprünglichen Ringkoordinaten.
  Unregelmäßige, weich beschattete natürliche Schneeverwehungen liegen auf
  der äußeren/oberen Seite des echten kalten Bogens, inklusive Schneeleiste
  am gerundeten Startende. Ansatz nur 1,6 Rasterpixel in die bestehende
  Bogenkante, keine weiße Übermalung der Fortschrittsspur. Sichtbare
  Winkelgrenzen bleiben 15°–345°, Schneeschicht niemals im Spalt oder vor
  dem bestätigten Fortschritt. Weicher Übergang von Frost Richtung Grün.
- **Physisch befestigte Eiszapfen:** Hauptgruppe am mathematisch echten
  Startkappenmittelpunkt 18,6°, Ansatz an dessen unterem sichtbaren Rand;
  drei kleinere Gruppen am jeweils berechneten unteren Ring-Silhouettenrand
  (`y` aus dem inneren Kreisbogen bei gleichem `x`). Spitzen hängen in der
  Bildschirm-Vertikalen nach unten, nicht radial und nicht auf dem Ring.
- **Gras:** zehn organische Gruppen mit abgestuften Höhen/Dichten wachsen aus
  dem realen inneren oberen Rand der unteren Ringschale in den Freiraum.
  Wurzelkoordinate auf innerem Kreis +1,1 UI-px, mit geometrischer
  Kompensation der Skalierung/Drehung um den UI-Node-Mittelpunkt; der Ansatz
  bleibt beim Wachsen wirklich an Ort und Stelle. Blades 12–34 px, dicht und
  höher im Zentrum, klein und farblich Richtung Herbst auslaufend.
  Tatsächlicher all-yaw-Audit der 169.703 POSITION-Vertices des unveränderten
  GLB: vertikale Projektionsgrenzen −179.3003/+173.5737 UI-px bei bestehender
  Kamera; höchstmögliche untere Globe-Ausdehnung liegt in der mittleren
  Grasschale etwa 40 px oberhalb der inneren Ringkante. Zentrale Grasgruppe
  bleibt ebenfalls unter dieser tatsächlichen Grenze.
- **Herbst:** acht statt drei verschieden große und getönte echte
  Blattsilhouetten innen/außen am warmen oberen linken Bogen, weiche kleine
  Schwebebewegung und individualisierte Grunddrehung, auch ohne Bewegung
  natürlich angeordnet. Keine Überlagerung des oberen Textes. Alle Motive
  erst nach ihrem bestätigten Winkel/Gate, Rücknahme und Epoch sicher,
  Ruhemodus statisch; tatsächliche Jahres-/Bogenrichtung unverändert.
- **Erster Planetframe:** vorhandene 768px Offscreen-Kamera darf bei echt
  vorhandenem Mesh bereits im ausgeschalteten Ladebild für höchstens 18
  geeignete Updateframes vorwärmen (danach aus, sofern kein Ladevorgang).
  Keine zweite Kamera, neue Welt oder Gate-Freigabe/Receipt. Dies adressiert
  den tatsächlich leeren `loading-final-01.png`-Planetframe, ist aber keine
  Garantie eines tatsächlich abgeschlossenen GPU-Renderpasses. Falls der
  erste native Frame dennoch leer bleibt, benötigt der Parent eine enge
  echte Render-World-Receipt-Seam für genau den Portrait-View/RenderTarget
  (statt künstlichem Delay oder behaupteter Renderbereitschaft).

**Belege:** 7/7 echte isolierte Rust-Quelltests PASS (0,15 s), inklusive
Schneekappe außerhalb Ringmitte und Spalt, tatsächliche bestätigte Winkel-
Grenzen, physische Tip-/Gras-Wurzelkoordinaten und echte GLB-Freiraumprüfung,
18-Frame-Vorwärmegrenze, alte Raster-/Gate-/Rollbacks. Komplettes tatsächliches
Child-/System-/ECS-Test-Metadata-Typchecking gegen vorhandenes Bevy 0.20.1
PASS, Rustfmt und Git-Diff-Prüfung. Zusätzlich tatsächliche CPU-Vorschauraster
1200×1100 ausschließlich aus denselben Produktions-Ring-/Schnee-/Natur-
Rasterfunktionen, Positionen, statischen Bewegungswurzeln und dunklem
Backdrop gerendert und visuell angesehen: weich geformte Schneeleiste sitzt
sichtbar auf dem Außenbogen, erste Eiszapfen hängen am offenen Startende,
Gras steht in der inneren Schale, Blätter schweben beidseitig des warmen
Bogens. Datei lokal `e341-art-direction-ring-preview.png`, ausdrücklich
Ring-Only-CPU-Artbeleg, keine native Spielszene. Neue native Bild-/Animation-
und erster Planetframe-Abnahme bleibt beim gemeinsamen Kernteam-Build.

## Viertes Art-Feedback: einzelne Eiszapfen statt wiederholter Reihen

Der Nutzer hat den übrigen Art-Direction-Pass `071b1083` im echten
CPU-Ringbeleg akzeptiert und nur die mehrfach skalierten Eiszapfen-Cluster
beanstandet. Dieser kleine Folgepass ändert ausschließlich die Eiszapfen;
Schneeauflage, offenes 15°–345°-Ringprofil, Gras, Blätter, Originalplanet,
Lade-Gates, Fallback und begrenzte Vorwärmekamera bleiben unverändert.

- Neun **jeweils individuell gezeichnete, zusammenhängende polygonale
  Silhouetten**, keine wiederverwendete Cluster-/Gruppentextur. Fünf
  verschieden lange und breite Zapfen direkt am abgerundeten Startende,
  vier unregelmäßig verteilte Einzelzapfen weiter auf der kalten Innenseite.
  Jeder einzelne besitzt einen unterschiedlich geformten, angefrorenen Hals,
  eigenen asymmetrischen Spitz-/Schulterverlauf und separate schattierte
  Eisfacetten. Keine waagerechte Schneeleiste als gemeinsames Trägerobjekt.
- Am Start folgt jeder Ansatz mit seinem eigenen `x` exakt der unteren
  Kreiskappe (`sqrt(r²−dx²)`), weiter auf dem Bogen dem inneren sichtbaren
  Kreisrand. Kleine echte Überdeckung in die Leiste statt freier Lücke.
  Alle Zapfen hängen senkrecht in Bildschirm-Schwerkraftrichtung. Sichtbarkeit
  pro Einzelzapfen über tatsächlich erreichte gefüllte Bogenabdeckung der
  realen Ansatzkoordinate (nicht bloß über eine Winkel-Schätzung); bei
  Rücknahme verschwinden unbestätigte Zapfen sofort. Alle Einzelsprites
  unveränderlich 80×80 RGBA8, 204,8 kB zusätzlicher Speicher gegenüber
  der alten einen gemeinsamen Icicle-Textur. Kein laufender Textur-Upload.

**Prüfungen:** 8/8 direkte isolierte Rust-Quelltests PASS (0,14 s), inklusive
neun tatsächlich verschiedene und jeweils zusammenhängende Alpha-Masken,
alle Hals-Ansatzkoordinaten, minimaler bestätigter Sichtbarkeitsschritt an
der tatsächlichen Ring-Geometrie und bestehender Schnee-/Globus-/Gate-
Regressionssuite. Der strenge zusammenhängende Rastertest erkannte zunächst
bei einem Entwurf eine zweigeteilte oberste Pixelzeile; konkrete Kontur
korrigiert und vollständigen Testlauf wiederholt. Aktualisierte tatsächliche
CPU-Ringvorschau `e341-individual-icicles-ring-preview.png` 1200×1100 aus den
Produktions-Rasterfunktionen neu erzeugt und visuell geprüft: natürliche,
getrennte unterschiedlich lange Zapfen direkt an der Bar, ohne wiederholte
Trägerreihen; übriges Bild erhalten. Vollständiges Bevy-0.20.1-Metadata-
Typchecking inkl. ECS-Testsignaturen PASS, Rustfmt/Git-Diff-Prüfung sauber.
Keine neue native GPU-Abnahme in diesem Arbeitspaket; gemeinsamer nativer
Ladebild-Nachweis weiterhin erforderlich.

## 01.01.2027 native final approved artwork
User explicitly approved the individual-icicle CPU preview 31.12 23:33; exact native 059e93fa SHA27840c... Medium fresh start proof Exit0/6509ms profile6d4b2a71916c1edf, actual opaque cover/current local spawn/assets/reveal and three stable frames; no save or paid Fleet proof. Actual screenshots loading-final-01/02 in private autostart-approved-ring-v2-medium-059e93fa-20270101-000207547570. Second actual native image shows the approved central original and final ring. First actual captured offscreen globe frame still blank; prewarm does not prove a real render target receipt, do not claim first-frame art visible. Final native approved design is integrated; renderer first-frame improvement separately pending. Normal Fieldbook unchanged.

## 01.01.2027 native Eiszapfen-Streckung

Der bestätigte CPU-Ring und die native Aufnahme unterscheiden sich bei den neun
separaten Eiszapfen: `ImageNode` verwendet standardmäßig `NodeImageMode::Auto`,
wodurch das quadratische 80×80-Original nicht die absichtlich hohen, schmalen
Einzelrechtecke wie in der CPU-Vorschau ausfüllt. Nur `NatureKind::Ice(_)`
verwendet jetzt Bevy 0.20.1 `NodeImageMode::Stretch`; die tatsächlichen neun
Texturen, Ansatzpunkte, Positionen, Abmessungen, Fortschrittsfreigaben und alle
anderen Ring-/Globus-/Naturbestandteile sind unverändert. Schneeatlas, Gras und
Blätter behalten ihr bisheriges `Auto`-Verhalten.

**Eigene Prüfung auf 9deb7972:** isolierter Rust-CPU-Test mit den echten
Bevy-0.20.1-Typen und exakt den produktiven `nature_placements`-/
`nature_image_node`-Funktionen: 1/1 PASS, neun Eiszapfen Stretch; alle zehn
Gras- und acht Blattplatzierungen sowie Schnee Auto. Separates Metadata-
Typchecking derselben Funktionen und des Tests über die originale
`bevy::ui::widget::NodeImageMode`-Importkette PASS. Die erste isolierte
Linker-Invocation mit dem gesamten Bevy-Obercrate fehlte das lokale Windows-
Importlib 0.52; gezielte Prüfung mit denselben echten Bevy-UI/Image/Asset-
Bibliotheken und dem vorhandenen Importlib lief erfolgreich. Kein Cargo-/GPU-
Build. `rustfmt --check` und `git diff --check` PASS. Beleg: isoliertes
`proof.txt`, SHA256 `d09b7fe92ff04a238e9239e66931bfa334f5780858cae0eb03fa1b348a1f2c1c`.
Erneute **native** Ladebildaufnahme mit tatsächlichen Zapfengrößen bleibt nötig;
dies ist keine neue visuelle Abnahme. Separater erster leere Globusframe
bewusst unverändert.

## 01.01.2027 final native Ice-only asset fit 
3959b136 normal exact SHA b6f32e08... Medium actual fresh start PASS Exit0/6631ms; actual final screenshot in autostart-approved-ring-v2-medium-3959b136-20270101-001642529132/loading-final-02.png (213843B) visually confirmed nine independent long/short gravity-down icicles, same approved ring, grass/snow/leaves/globe, 30-degree opening. First screenshot still blank globe (74289B); separate true renderer receipt pending, no first-frame art claim. User delivered final actual screenshot 00:24. This is native initial-start only, not full product package/save/fleet/Koop/audio acceptance.
