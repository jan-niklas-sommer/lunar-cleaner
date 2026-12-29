# Geometrieprüfung der Arbeitsroboter

Die Prüfung liest die exportierten Dreiecke und Knoten aus den sechs GLBs in
`assets/models/bots/arbeitsroboter/`. Die unveränderten E46-Dateien eine Ebene
darüber liefern die Vergleichsanker und die Hülle aus E268. Die Prüfung
verwendet `geo.py` aus dem Projekt und das mit Blender 4.5.18 LTS gelieferte
NumPy und BVH. Im Wurzelverzeichnis des Projekts ausführen.

```sh
blender -b --factory-startup --disable-autoexec --python-exit-code 1 --python art/robot-visual-upgrade/qa/test_qa.py
blender -b --factory-startup --disable-autoexec --python-exit-code 1 --python art/robot-visual-upgrade/qa/check.py -- --report art/robot-visual-upgrade/qa/report.json
```

Der erste Aufruf testet unter anderem absichtlich verschobene Anker,
durchdringende Flächen, eine verdeckte Lampe, einen schiefen Auslass und eine
fehlerhafte Normal Map. Der zweite erzeugt den [Messbericht](report.json)
mit SHA-256 der Eingaben. Fehler ergeben einen Exitcode ungleich null.
Für Einzelproben hinter `--` nur `--model grosser_roboter --lod 1` angeben.
Der Vergleich zwischen Stufen setzt einen Lauf ohne `--lod` voraus.

## Was wird gemessen?

- **Dateien und Materialien.** GLB-Aufbau, Indexbereiche, Dreiecke,
  Flächenausrichtung, Normalen, Tangenten, UV-Fläche, Vertexfarben und PBR-Werte.
  Beide eingebetteten Laufbandtexturen werden auf PNG-Prüfsummen,
  U-Wiederholung und Identität über die Stufen geprüft. Die Basis der Normal
  Map muss zur UV-Richtung passen.
- **Anschlüsse.** Vergleich der Weltpositionen aller alten Funktionsanker,
  der lokalen Gelenkhierarchie und der sechs Radachsen mit `aufstand_m`.
  Je Statuslinse prüfen drei Strahlen bei 15°, 30° und 45° Aufsicht aus der
  zugehörigen Front- oder Heckrichtung die freie Sicht zum Linsenzentrum.
- **Konstruktion in Ruhe.** Auf 1 µm gerundete Punkte verbinden UV-Nähte.
  Offene oder doppelte gerichtete Kanten, doppelte Dreiecke und Inseln ohne
  positives Volumen werden gemeldet. Die Inseln müssen zusammenhängen.
  Kontakt gilt bei BVH-Überlappung oder einem Eckpunkt bis 0,15 mm an der
  Gegenfläche. Die Suche nach Z-Fighting erfasst gleichgerichtete Flächen
  mit Normalenskalarprodukt über 0,99995, Abstand unter 0,1 mm und projizierter
  Überdeckung über 0,05 mm². Direkte Nachbarflächen mit gemeinsamen Punkten
  innerhalb einer Insel sind von dieser Näherungsprüfung ausgenommen.
- **Bewegung.** Je Heizkopf 9 Schwenkstellungen über ±30° bzw. ±16° und
  12 Neigungen von −75° bis +9°. Die Kombinationen laufen gegen das Chassis
  und alle 27 Kombinationen aus Nicken, Rollen (je ±1,2° und 0) und Federhub
  (±4 mm und 0). Jedes Rad dreht in 15°-Schritten. Dazu kommen drei
  Blinzelstellungen. Durchtritte werden über echte Dreieckskanten und
  Gegenflächen gesucht. Nur an den in [motion.py](motion.py) räumlich
  begrenzten Lagerstellen sind Steck- und Dichtungskontakte zulässig.
- **Freiraum.** Die minimale Bodenfreiheit des Heizkopfs über die gesamte
  Neigung, die Trennung unabhängiger Nachbarköpfe, die Rollenhülle gegen
  die Bandinnenseite und die äußere E268-Hülle werden zusätzlich analytisch
  geprüft. Der E268-Puffer beträgt 0,08 m im Spielmaß. Bei Bandkontakt und
  Durchtritten berücksichtigt die Prüfung 0,2 µm Float32-Rundung.
- **Wärmeachse.** Die Lippe muss mittig in der lokalen XY-Ebene von
  `HeatOutlet` liegen. `rim_radius_mm` misst den Inkreis der inneren
  Lippenkontur, `recess_mm` die Tiefe bis zum ersten axialen Treffer.
  Bei nach unten gerichteter Arbeit (Y-Anteil ≤ −0,75) muss der Strahl
  entlang lokal −Z bis zur Aufstandsebene frei bleiben. Bei gerader
  Ausrichtung und −71,565° erreicht er dort den Z-Wert von `Effect`.
- **Detailstufen.** Abnehmende Dreieckszahl, höchstens 400.000 Vertices,
  gleiche Gelenke und unveränderte Materialdefinitionen für alle verbliebenen
  Materialien. Die Silhouettenmessung vergleicht belegte Bildpunkte aus vier
  orthografischen Richtungen bei 160 × 160 Pixeln (Schnitt durch Vereinigung).

Geometrische Toleranzen und Federhub gelten vor Multiplikation mit
`modell_breite_m` aus `assets/balancing.toml`. Die Zahlen im Bericht sind
bereits im Spielmaß. Negative Bandabstände innerhalb der Rundungstoleranz
geben die gemessene Abweichung vom Tangentialkontakt wieder.

Die Dreiecksprüfung untersucht die angegebenen Posen und Anschlüsse.
Sie unterscheidet verdeckte feste Steckverbindungen innerhalb einer starren
Baugruppe nicht automatisch von sichtbaren Fehlern. Die Aufstandsebene ist
lokal eben. Kontakte im Gelände, die sichtbare Wirkung von Material, Animation,
3D-Effekt und LOD-Übergängen sowie die Bevy-Importe müssen am Spielmodell
gesondert geprüft werden.
