# E254 – echte Bildschirmreflexion auf bestaetigt feuchtem Boden, Quellschnitt

**Noch kein nativer Anschluss, keine Ausfuehrung und keine Abnahme.** Der
bereits bestehende High-Wasserreflexionskandidat und die bisherige E251
Bodenpigment-/Nassmaske bleiben unveraendert. Ihre identischen WESL-Helfer sind
nur in gemeinsam importierbare Dateien verschoben. Keine neue Kamera, kein
weiterer HDR-/Tiefenpuffer, keine neue Geometrie, kein Frost-/Kollisions-/Walletzustand.

- `global_reflection.wesl`: unveraenderter bestehender E254 Ray-/Depth-Zeuge
  mit Reverse-Z, max. 16+3 echten Abtastungen, Rand-/Distanz-/Dicken- und
  Vorder-/Hinter-Kreuzungspruefung. Der vorhandene Wasseraufruf bleibt exakt.
  `global_melt_wetness.wesl`: identische bestätigte lokale Atlas-Deckung,
  inklusive Zell-/Cube-Rand, keine groessere oder neue Nassflaeche.
- `current_reflection_camera` ist ein reiner aktualisierter Lesebeleg des
  EINEN bestehenden opt-in High HDR/DepthPrepass/MSAA-Off/Transmission-
  Besitzers, inklusive tatsaechlicher Kamera/Geraetegeneration und
  Wasser-Material-Sentinel. Kein zweiter Besitzer einer Transmission,
  keine Aktivierung durch dieses neue Material. Fehlt der echte View-Satz,
  liefert der Shader null; die vorhandene Boden-PBR-Farbe und Rauheit bleiben.
- `WetMirror` ist ein noch nicht installiertes Material fuer einen spaeteren
  optischen Draw auf **exakt demselben** vorhandenen Erd-Mesh-Handle und
  derselben Welttransformation. Sein Standard-Vertexpfad, Backface-Culling,
  DepthCompare::Equal, kein DepthWrite, kein Shadow/Prepass/OIT verhindern
  einen zweiten Boden und Durchscheinen durch naehere opaque Geometrie.
  Es nutzt exakt das vorhandene Ground-Wetness-Atlas-Handle und seinen
  Seekantenradius, kein zusaetzliches Texture-Asset. Das ist ein weiterer
  Draw, kein weiterer Vertexbuffer oder geometrischer Collider.
- Nur bestaetigte nasse, feine und nicht unter Wasser liegende Pixel unter
  18 m koennen die bestehende Kopie abfragen; frueher Nullpfad fuer trocken,
  fern, Wasser, Front/Normalfehler oder falsche View-Shader-Variante.
  Schwache Fresnel-/Nass-/Alter-/Konfidenzdeckkraft mischt ausschliesslich
  echte bereits belichtete HDR-Hitfarbe, ohne erneute Beleuchtung/Tonemap.
  Bei ungueltigem oder fehlendem Treffer exakt transparenter optischer
  Pass: keine nachgemachte Bildschirmreflexion. Kein neuer Sky-/IBL-
  Fallback behauptet; bestehende Nass-PBR-Beleuchtung unveraendert.
- Der native Anschluss ist separat: nur aktuell veroeffentlichte, tatsaechlich
  nasse maximal vier Erdflaechen des einen Streamers, keine staged Meshes,
  kein Ersatzkontakt/kein Save, sofortiger Abbau bei Ladezustand, LOD-/
  Rebase-/Profil-/Sitzungswechsel oder trockener Maske. Aktueller HD-/Kamera-
  Zeuge und Ignore-Kontakttag erforderlich. Road-/Objektnassreflexion ist
  in diesem Quellschnitt nicht vorgetaeuscht.

E250-Abnahme nach Anschluss: kompilierte WESL-Varianten und tatsaechlich
vorhandenes View-Binding; sichtbare echte Reflexionskorrelation von Original-
Baum/Haus/Fahrzeug auf gerade freigelegter trocknender Erde bei Tag/Abend,
ausschliesslich auf bestaetigter Nassmaske, Schneekante/Strasse/Verdeckung,
DepthEqual bei TAA/Rebase/LOD, Fallback am Bildrand und in Low/Medium/
unsupported, keine Aenderung der alten Wasser-/Frost-/Kollisions-/Wallet-
Darstellung. Tatsaechliche Zusatzkosten von maximal vier Draws und der nur
einmal vorhandenen HDR-Kopie messen. Keine Native-/GPU-/CPU-Probe ausgefuehrt.
