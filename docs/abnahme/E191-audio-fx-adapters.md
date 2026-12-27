# E191 – produktive Audio-/FX-Anbindung (Teilnachweis)

Stand: Quellintegration `3899126` / `328b579`, auf Basis Studio-Abnahme `4340938`.
Keine eigenständige Studio-Registrierung, keine Änderung der Studio-Assets, keine neue
Netz-/Save-Simulation, keine native Abnahme oder Schließung von E191 durch diesen Stand.
Core-Plugins genau einmal in den echten App-Bau einbinden:
`fx::studio_bridge::StudioConfirmedFxPlugin`,
`audio::studio_ambience::StudioAmbiencePlugin`. Beide folgen dem echten lokalen
`LocalPresentationSet::Feed` und liefern vor `StudioSet::ApplyInputs`.

## E177 und E179 – tatsächliche Kontakte, Zuständigkeiten

- Das Visier verwendet eine frische positive E110-Bestätigung (Sequenz, direkter
  Volumenanteil, echter Kontaktort) und den eindeutigen ThermalHit des tatsächlichen
  Host-Fixed-Ticks. Kein Impuls allein aufgrund der Eingabe, ausgewählten Waffe oder
  eines schnell wechselnden Werkzeugschlüssels. Misch-/unbekannte Familien werden
  verworfen. Lokaler Atem nahe dem Auge, lokale Brenner und nahe tatsächliche
  Projektilkontakte werden getrennt klassifiziert. Snapshot-/Modal-/Fahrzeug-
  wechsel verhindern nachgeholte Kontakte. Nach dem Studio-E233-Handoff
  (0d3342b) sind Renderursprungswechsel keine Visier-Epoch-Wechsel mehr:
  stabile lokale RoundSetup-Generation, monotone echte Receipt-Floor über
  gleiche Runden-Resnapshots, und aktueller f64 Render-Origin nur für Kontakt-
  Koordinaten. Kameraersatz/Resnapshot kann den View kurz trennen, ohne
  die verbrauchten Sequenzen zurückzusetzen.
- Die alte Atemwolke/E53-Primärdarstellung bleibt Eigentümerin; das Visier ist nur
  Frost bzw. optischer Rückstand. Separate reduzierte Bewegung, Flash- und
  Visierpräferenzen aus Core. Autoritative Kamera und Aim werden nicht verändert.
  Kamera-Reaktion bleibt deaktiviert bis ein sicherer separater Render-Copy im
  laufenden Spiel nachgewiesen ist.
- E179 erhält nur tatsächlich noch montierte, importierte Modelle mit explizitem
  E154-HOT-Flag und frischem realen Brennerkontakt. HeatOwner enthält Spieler-ID
  und Entity-Generation; warme Modelllippe am vorhandenen dekorativen Outlet,
  keine erfundenen Metalltreffer. Nach Advance erweitert WearSet genau die frische
  E154-HOT-Baseline, statt Materialparameter aufzuschaukeln.
  Kein zweiter E53-Funken/Beleuchtungs-Owner, E108 und E110 bleiben unverändert.
  Eis-/Steinkontakte werden nicht als Metalltreffer ausgegeben.
- **Nicht vollständig:** Protocol 5 überträgt E110-Layerkontakte/Receipts, aber nicht
  ThermalHit-Familien. Gäste verwenden weiterhin die bestehenden bestätigten
  E110-Effekte; das neue family-spezifische Visier/HOT wird bei fehlender
  eindeutiger Familieninformation bewusst nicht angesteuert. Kein kosmetischer
  Simulations- oder Protokollkanal als Abkürzung. Spätere Gameplay-Receipt-Erweiterung
  bedarf eigener Prüfung. Legacy-Oberflächenmodus ohne E110-Volumenreceipt
  bleibt bei den vorhandenen Effekten.

### E233-Core-Handoff (noch keine native Spielabnahme)

Studio E233 liefert VisorWorldAnchor für seine sechs ungeparenteten
Rückstandswurzeln. Der Core-Adapter spiegelt deren jeweilige absolute
Position nach dem bestehenden VisorSystems::Draw noch in Update in
AbsolutePosition; der einzige vorhandene WorldOriginPlugin repositioniert
die Wurzeln zusammen mit der MainCamera im tatsächlichen Recenter-Frame
vor Transform-Propagation. Der Ursprung der Kamera und das autoritative
Aim werden nicht verändert. Kein zweiter Welt-/Effektbesitzer und keine
eigenen Studio-Änderungen. Tests prüfen stabile tatsächliche Runden- und
Receipt-Identität, f64-Koordinatenwechsel, neue Sequenz nach View-Wechsel
sowie die Core-Ankerbindung mit echtem WorldOriginPlugin bei >1000 m.
Der Studio-Standalone-Bildnachweis ist nicht gleich der produktiven
Host/Gast-Prüfung; diese bleibt separat offen. E179 behält seine bestehende
Lebenszyklus-Generation unabhängig vom Visier.

## E180 – genau ein echter Mixer und ein Waldbett

- Der bestehende E110-Scan liefert nur die tatsächlich aufgetauten, veröffentlichten
  Bauminstanzen (absolute Schwerpunktsposition, Anzahl, Entfernung). Bestehende
  einzelne Waldrufe bleiben; die alte Dauerschleife `ice_layer/forest_wind` wird bei
  Installation des neuen Ownership-Plugins exklusiv außer Betrieb genommen.
- Hangar verwendet die echte gedeckte Deckgeometrie mit weicher Randblende und
  maximal 65 % Shelter (offene Seiten); keine erfundene geschlossene Tür oder
  Ventilationsquelle. Eigene Fahrzeugkabinen behalten den existierenden Mix,
  das offene Hovercraft bleibt Außenraum. E127 besitzt noch keinen autoritativen
  Wetterfeed: Wind-/Sturmmodulation neutral 0, keine simulierte Wetterlage.
- Der ClipBank-Adapter öffnet ausschließlich vier exakte kanonische Pfade aus
  der E180-Definition; Datei-Framezahl und 48 kHz werden geprüft.
  `studio/ambience/{ice_wind,hangar_air,released_forest,ice_storm}.wav` müssen
  in der echten E171 Paketliste enthalten sein. Keine generelle Öffnung von
  `assets/studio`, keine zweite Engine, keine neue Audiohardware-Schnittstelle.
- Studio-Priorität gilt nur relativ im vorhandenen Ambience-Pool; harte Kapazitäten,
  bestätigte Warn-/Maschinenpriorität, vier feste Busbudgets und echte lokale
  Lautstärkeregler bleiben. Ducking bezieht sich ausschließlich auf tatsächliche
  lokale bestätigte `motion_reserve`/ `motion_empty`-Anfragen, keine künstliche
  Warnung und kein zweiter abgespielter Asset-Pfad.
- Rotierte Arc-geteilte Mono-PCM-Ansicht nur beim Allokieren eines virtuellen
  Loops: Offset → Ende → 0 → Offset; volle Dauer und gleiche Loopgrenze.
  Laufende Source nie seeken; stumme E180-Quellen können virtualisiert werden;
  lokale Epoch-Uhr bleibt unabhängig von Raumwechsel, gemuteten Bussen oder
  Poolbelegung. Regressionen prüfen Rotationsfolge, identischen Speicher/
  Dauer, erlaubte Assetpfade, tatsächliche Cue-Priorität und Warnfenster, reale
  offene Hangar-Geometrie. Noch keine native Mixer-Reallokations-/Hörabnahme.

## E118 – bekannte Raumklangrichtung ausdrücklich offen

Der Studio-Handoff Abschnitt 4 dokumentiert für **Bevy 0.20.1 und Rodio 0.22.2**
echte Prozessaufnahmen und eine unabhängig überprüfte falsche Richtung:
linke Raumquelle R/L +2,404 dB statt Equal-Power −3,822 dB, rechte −2,522 dB
statt +4,180 dB. Der vorhandene produktive `SpatialAudioSink` wurde hier nicht
umgeschrieben. Ein tauschen aller Kanäle würde die ebenfalls richtungsabhängige
Dämpfung nicht korrigieren. Daher E180 **nicht als vollständig abgenommen**
und keine Aussage zur subjektiven Hörbarkeit.

Vorschlag für eine separat koordinierte E118-Korrektur: eine Stereo-PCM-Ansicht
pro real räumlicher Source im existierenden Mixer, gemeinsame Samples/Phase,
atomare L/R-Gains aus tatsächlicher Kamerabasis und absoluter Quellenposition,
equal-power, Distanzabfall genau einmal, bestehender gewöhnlicher AudioSink statt
zusätzlicher Rodio-Spatial-Dämpfung. Nicht-räumliche Mono-Quellen, Busregler,
Warnungsreserve, Pitch/Loop/Virtualisierung unverändert. Kein Austausch des
gesamten Mixers und kein Patch an Studio. Erst gezielte Regression einschließlich
Mitte/links/rechts/Distanz/Rotation/Floating-Origin/kontinuierlicher Reallokation;
dann echte isolierte Prozessaudioaufnahmen derselben Route vergleichen.
E110, E180, Partnerquellen, Fahrzeugmotoren und Warnungen müssen zusammen
bestehen. Kein globaler Loopback, Mikrofon oder Eingriff in Benutzerlautstärke.

## Verbleibende echte Abnahme

Native normale Runde: tatsächlicher Atem/Brenner/Projektilkontakt, ausbleibende
Fehlauslösung leer/wechselndes Gerät, Kamerawechsel/Shop/Disconnect/Join, Visier
aus/ein und reduzierte Bewegung; warmes Modell mit und ohne freigegebenes HOT,
Abklingen und Erhalt des alten E53/E110, Kameraverhalten/Aim unverändert.
E180 tatsächlicher offener Eisraum, überdachtes Deck und freigegebener
Wald, keine doppelte Dauerschleife, Warnsignal unter Motorlast, Mute/unmute,
Pool-Reallokation ganzer Zyklus und korrekte räumliche Richtung. E127-Sturm,
Gäste-Visierfamilien, sichere Render-Copy-Reaktion und E118-Raumrichtung müssen
separat belegt werden. Technische Tests allein ersetzen diese native Prüfung nicht.
