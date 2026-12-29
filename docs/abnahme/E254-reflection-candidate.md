# E254 – expliziter High-Reflexionskandidat (Quellstand)

**Nicht kompiliert oder ausgeführt; keine Shader-, Bild-, Leistungs- oder Spielabnahme.**
Der normale Wasserpfad bleibt unverändert: dieselben geklippten radialen
Stream-Meshes, UV-Tiefe, PBR-Farben, Wellen, Fresnel, Uferalpha und Bodenoptik.
Low und Medium sowie normales High verwenden weiterhin ausschließlich den
vorhandenen gemalten Himmel als stabilen Reflexionsersatz.

## Tatsächlicher Bevy-0.20.1-Anschluss

- Nur mit `FOREST_WATER_REFLECTION_CANDIDATE=1` und tatsächlich gewähltem High
  wird die kleine Kandidaten-Systemressource installiert. Keine neue Kamera,
  kein eigener Rendergraph, kein pro See angelegter Spiegel.
- Das vorhandene einzelne aktive perspektivische `Camera3d`-HDR-Bild muss
  einen bereits vorhandenen echten `DepthPrepass` und `Msaa::Off` haben;
  Spiel-Weltlayer aktiv, gültige physische Auflösung, kein Main-Pass-
  Auflösungs-Override. Die Wasserprobe legt ausdrücklich keinen DepthPrepass
  an und ändert kein AA. Der E252-SSAO-Kandidat kann den vorhandenen Pass
  liefern; dieser ist seinerseits noch nicht abgenommen.
- Das tatsächliche RenderDevice und der Adapter werden einmal je
  Änderungsgeneration auf die im gepinnten Renderer verwendeten
  `Rgba16Float`-Farb- und `Depth32Float`-Tiefenformate sowie erforderliche
  Copy/Binding/Render-Usages geprüft. Die Farbkopie muss filterbar sein.
  Maximal 4,194,304 physische Target-Pixel (~32 MiB RGBA16F); kleinere
  ungültige, übergroße oder nicht unterstützte Ansichten fallen zurück.
- Die bereits gemeinsam genutzte `ExtendedMaterial<StandardMaterial,...>`
  behält AlphaMode::Blend. Ausschließlich der aktive Kandidat setzt
  einen kleinen positiven Specular-Transmission-Sentinel: Bevy klassifiziert
  ein tatsächlich lesendes Material vor der Blend-Klassifikation als
  Transmissive (bevy_pbr material.rs / pbr_material.rs). Das weiterhin
  alpha-geblendete Material schreibt keine Wasser-Tiefe. Die benannte
  Shader-Funktion setzt die PBR-Specular-Transmission selbst auf null;
  der Sentinel ist kein zusätzlicher sichtbarer Brechungseffekt.
- Bevy ScreenSpaceTransmission mit genau einem Schritt kopiert die
  aufgelöste opaque HDR-Farbe vor der transmissiven Phase; nur bei wirklich
  sichtbaren transmissiven Objekten. Der Kandidat installiert `steps=1`,
  Low nur wenn zuvor keine Transmissionskomponente vorhanden war. Ein
  vorhandener Ein-Schritt-Pass wird unverändert benutzt; Mehrschritt-Pässe
  werden nicht umkonfiguriert. Beim Rückfall wird der Sentinel zuerst auf
  null gesetzt und nur eine selbst eingeführte, unveränderte Komponente
  entfernt. Kamera-, DepthPrepass- und TAA-Lebenszyklen bleiben dem
  bestehenden Besitzer vorbehalten. Ohne richtigen Bindings-Satz ist der
  Shader weiterhin nur der ursprüngliche Himmelspfad.

## Optik und feste Grenzen

`global_water.wesl` benutzt nur bei diesem tatsächlichen Bindings-Satz
das Bevy-View-Transmission- und Prepass-Depth-Texture-Paar. Ein richtiger
normalbasierter Reflexionsstrahl in der bereits rebaseten Welt wird bis
maximal 24 m mit bis zu 16 Tiefentaps, dichter am Ursprung, und drei
Verfeinerungstaps geprüft. Reverse-Z wird in echte View-Meter rekonstruiert.
Nur eine beobachtete Front-zu-Hinter-Oberflächen-Kreuzung mit passender
Tiefe, Abstand und oberhalb der Wasseroberfläche ist ein gültiger
Treffer. Offscreen, fehlende/unechte Fallback-Texture, Himmelstiefe,
unbestätigte Kreuzung, Rückseite, Ufernähe, zu große Entfernung oder
zu starke Penetration bleiben beim bestehenden Himmel. Distanz,
Bildrand, Neigung und Rauheit blenden kontinuierlich aus. Die echte
HDR-Farbprobe wird in den bestehenden Fresnel-Anteil gemischt, nicht
erneut beleuchtet/tonemapped oder an Alpha geschrieben.

Es handelt sich damit um einen begrenzten, echten Screen-Space-
Reflexions**kandidaten** auf dem transparenten Forward-Material, nicht
Bevys deferred SSR. Nicht im sichtbaren DepthPrepass vorhandene oder
offscreen gelegene Geometrie, transparente Objekte und verdeckte
Flächen sind nicht zuverlässig reflektierbar. Der Speicherpunkt und
die Stream-Geometrie bleiben unverändert.

## Gemeinsame nachgelagerte E250-Abnahme

- Pinned WESL und Rust wirklich kompilieren, insbesondere alle bisherigen
  Shader-Varianten und High-Transmission-Spezialisierung.
- Tatsächlich vorhandene Renderer-/Viewport-Gates mit Unterstützung und
  Rückfall; normaler High, Low/Medium und beide Kandidaten opt-in/off,
  Menü/Fokus/Resize/Camera-Rebase und Abbau; kein dauerhaftes AA/Depth-
  oder Transmission-Leak.
- Lokale Seen verschiedener LODs und steile Ufer, Baum/Haus/Fahrzeug
  sichtbar am Ufer: echte dynamische Reflexionskorrelation, Bewegung,
  sichere Ausblendung am Bildrand und bei Verdeckung, keine zweite
  Wasserfläche, keine Z-Fights/Naht/Alphaänderung, Tag/Nacht.
- Native GPU-Kosten der realen Farbkopie und Tiefentaps auf tatsächlicher
  Zielhardware gegenüber unverändertem High messen; keine Schätzung als
  gemessene Leistung ausgeben. Bis zu dieser Abnahme bleibt die Option
  ausdrücklich experimentell und standardmäßig aus.
