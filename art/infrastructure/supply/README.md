# Cozy Versorgung und Automation - Kandidaten, nicht aktiv

8 eigenstaendige Originalmodelle, jeweils echte GLB LOD0/1/2 (24 GLBs).
Der bisherige Dateiname ist zugleich die stabile Kandidaten-ID: gasanschluss,
pipeline, pipe, coupling, pipe_support, solarzelle, speicher, gasfeld.
Keine produktiven Modelle, Spielwerte, Registrierungs-, Studio- oder
Simulationsdateien veraendert. Keine Drittassets oder Zusatzlizenzen:
vollstaendig prozedurale Originalarbeit fuer dieses Spiel, in Anlehnung an die
bestehende E40/E47 Konstruktionssprache und das abgenommene Natur-Feldbuch.

## Gestaltung und Referenz

- Vorher: vorhandene E47 GLBs, README, bevy_contact.jpg und alte
  Overview/Detail-Dateien; Cozy-Referenz: art/vegetation/review/evidence/gallery-desktop.png.
- Farbsystem: warmes mattes Elfenbein, Salbei/Petrol, Metallgrau, sparsame
  Apricot-Klemmen, dunkle eingesetzte Anzeige, Blauton der PV-Zellen.
  Geformte Sockel, Lagerung, Manschetten und gut sichtbare Anschlussfugen.
- Gasanschluss: isolierte Saeule mit erkennbarer Anschlusshuelse, abgestuetzt
  am Sockel; Pipeline: kompakter runder Verteiler mit geschuetzter Anzeige.
- Speicher: geschuetzte Instrumente, sichtbare Buchsen/Clamps, leere
  Ladebalken; Solar: eingerahmte versenkte Zellen, Mastlager und Kabelkanal.
  Alle Status-/Fuellsignale bleiben der CPU/Host-Simulation vorbehalten.
- Rohr und Muffe: jeweils **eine** geschlossene Materialband-Flaeche statt
  koaxial ueberlagerter Dekoschalen. Rohrachse +Y, Laenge 1, Radius 1 bzw.
  Muffe 1,18; profilierter Innenradius der Muffe 1,045-1,08 als visualisierte
  Montagefreiheit. Bestehende Rohr-/Auflager-Skalierung und Gap unveraendert.
- Auflager: geschlossene durchgehende geschwungene Halbschale mit dunkler
  Isolation, nicht mehr zwei aneinander gesteckte Quader. Tatsaechlicher
  Radius 0,20 m bei y=0,40; alle LODs halten den Bohrungsfreiraum ein.
- Gasfeld: flache organische Mineralformationen um ein zusammenhaengendes
  jadefarbenes Becken mit niedrigen Mint-/Cyan-Kristallfinnen. Keine neuen
  Simulationsobjekte oder Effekte. Gleiche Positionen aller 12 Hauptnodulen
  und des Zentrums ueber alle LODs; nur Silhouettentessellierung und kleine
  Splitter am Fern-LOD variieren. Maximaler Radius 3,978-4,001 m.

## Reproduzierbarkeit und unabhaengige geometrische Pruefung

Vom Repo-Root:

    python -B art/infrastructure/supply/build.py
    python -B art/infrastructure/supply/validate.py

Keine Schreiboperationen ausserhalb dieses Kandidatenverzeichnisses; beide
Skripte verwenden lediglich die Python-Standardbibliothek (Generator nutzt
die vorhandenen Model-Primitiven aus tools/model_art.py).

Tatsaechliche unabhängige GLB-Byte-Readback-Pruefung, siehe metrics.json:
24/24 genuine GLBs; alle originalen benannten Leer-Anker einschliesslich
lokaler/Welt-Translation, Rotation und Elternschaft exakt erhalten. Alle
Dreiecke endlich, Gueltigkeits-/Index-/Flaechentests gruen; keine identischen
Dreiecksflaechen. Materialunterteilungen zusammen verschweisst, 40.788
Kanten je genau 2x belegt (1 µm Rundung), konsistente Orientierung und
positives Volumen aller benannten Festkoerpergruppen. Bewusste verdeckte
Einbindungen von Montageteilen bleiben erhalten; dies ist keine globale
Dreiecks-SAT-Pruefung aller sich beruehrenden Festkoerper.

- 13.156 / 8.580 / 5.456 Dreiecke (Summe LOD0/1/2). Jeder Modell-LOD
  hat weniger Dreiecke; Fernstufe rund 41,5% der Detailstufe.
- Rohr/Muffe: echte aus GLBs eingelesene innere Profilringe mit konservativer
  radialer Kreis-Huelle und minimaler polygonaler Innenkreisweite; 0°,4°,8°,12°
  representative Biegung auf dem Bisektor, y-Skalierung 0,18, Rohrskalierung
  Radius 0,20, Gap 0,018-0,055. Alle 12 Varianten >=1,046 mm Freiraum.
  Am 12°-Bogen lagen fruehe Fernstufen ca. 3 mm im Rohr; die 16-Segment-
  Fernstufe mit aufgeweiteter Innenfase wurde korrigiert, erneut geprueft.
  Verifizierter kleiner Winkelbereich, keine Behauptung fuer beliebige
  Kanten, Endpunkte, Planetentrajektorie oder Fremd-LOD-Mischung.
- Auflager: Projektion **aller** tatsaechlichen Dreieckskanten in die
  Rohrquerschnittsebene (einschl. Signatur falls Zentrum in Dreieck).
  Mindestabstand 0,201535 / 0,200954 / 0,200494 m vs. 0,20 m Rohr.
- Feste produktive Anzeigeebenen aus src/models/supply.rs: 81 Abtastungen
  je Anzeige bzw. 246 Speicher inkl. realer Fuellsegmente, ueber alle
  LODs, 1.467 Messpunkte (je 3*81 +246, mal 3). Mindestfreiraum 2 mm.
  Frueher Pipeline-Status wurde knapp durch den Metallring ueberdeckt;
  die Ringoberkante wurde nach realer Ray-Messung gesenkt.
- Siehe review/*_angles.png: jeweils 3 separat gerenderte Winkel derselben
  exportierten Geometrie, review/*_lods.png: Original | LOD0 | LOD1 |
  LOD2, alle mit derselben Kamerarichtung. Originaldarstellung verwendet
  Basisfarben ohne KTX-/PBR-Detail; CPU-Z-Puffer, nicht Bevy. Tatsaechliche
  PNGs nach den Korrekturen angesehen. review/actual_pipe_joint.png:
  aus den exportierten GLBs zusammengesetztes gerades Original-Segment-
  Mass mit realer Gap/Muffen-Skalierung.

## Rest-Gates

Persoenliche Freigabe und native Bevy-Abnahme bleiben offen. E47/E74
Bauvorschau, Live-Anzeigen, Gasfluss, dynamische Gefahren-/Laderadien,
E109 reale gekruemmte Rohrpfade und Auflagerkontakte, E191 Koop/Rejoin,
echte Materialien mit Doti-Studio-Trimvertragsabgleich; LOD-Popping,
gemischte LOD-Stufen, Lade-/Screen-Visibility, dichte Rohrnetz-/GPU-
Performance im produktiven Spiel messen. Die hoeheren LOD0-Dreieckszahlen
gegenueber Originalen erfordern diese Performance-Pruefung. Keine native
Spielsitzung, kein GPU- oder Cargo-Lauf, keine Ticket-Abnahme behauptet.
