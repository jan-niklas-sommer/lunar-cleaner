# E260: wirklicher Gast-Hauch am Originalspieler (Quellkandidat)

Nur Host-Praesentation eines echten neuen authentifizierten V8/V9/V10-Hauch-
Vorgangs (`HostAction::remote_accepted_breath`). Keine Wiederholung von ACK,
Ablehnung, altem Snapshot oder gehaltenem Input; aktuelle Quelle, Bindung,
Ausruestgeneration und tatsaechlich simulierte Gastpose muessen passen.
Kein zusaetzlicher Heat-/Kontakt-/Wallet-/Soundbesitzer. Zunaechst bewusst
nur kurze neutrale 3D-Atemwolke am Koerper, kein erfundener Aufschlag oder
vom Gameplay-Kamerapunkt emittierter Strahl. Crouch, Seated, Swim, nasse
oder nicht bestaetigte stehende Pose werden nicht dargestellt.

Die drei originalen `models/player/guest{,_lod1,_lod2}.glb` begutachtet:
Camera-Knoten als Kind des `Joint_Head` (lokal 0/.23/-.16, Head 0/1.47/0),
kein Mouth-Knoten. Die echte sichtbare `Kleidung/Schal`-Primitive (LOD0/1
Mesh6/Primitive11; LOD2 Mesh4/Primitive10) wird anhand ihres tatsaechlich
geladenen Assetpfads, Materialpfads, Knotens, Vertex-/Indexbestandes und
ihrer originalen skinned Joint-Matrizen gelesen. Der vorderste reale
Dreieckspunkt bei x=0, y=1.58 muss aus dem aktuellen Modell bei z=-.204 bis
-.190 liegen und nahe dem bisher gemessenen unteren Visierabschluss sein.
Der Punkt bildet das reale Auslasszentrum. Keine synthetische Ersatzposition
bei fehlender Mesh-/Skin-/LOD-/Sichtpruefung. Der vorhandene Kopf bleibt in
seiner tatsaechlichen bisherigen Ruhepose; Schwimmhaltung wird nicht
ueberschrieben. Baryzentrischer Dreieckszeuge wird pro echtem kurzen Vorgang
ermittelt und fuer denselben aktuellen Mesh-/Root-/Indexzeugen wiederverwendet.

Die neue native Helferquelle ist noch nicht ohne die tatsaechliche
LatePaint-/Offenvolumen-Anbindung aktiviert. `record` liest die wirklichen
Host-Events im nativen Dispatch; `wants_late` meldet nur einen aktuellen
kurzen Kandidaten. Der spaetere `present_late` muss nach tatsaechlich
bestaetigtem Objekt-/Buch-/Transform-/Sichtstand die bestehende neutrale
Scene-/Terrain-Offenvolumenpruefung fuer die konservative ganze Wolke
aufrufen. Wenn diese Pruefung fehlt, keine Darstellung. Danach ein
`SharedToolEffects`-Stroke mit `atem` in denselben bestehenden festen Pool,
keine zweite Zeichnung. Dauer 460 ms, maximal eine aktive lokale
Praesentationszeile; Fokus, Karte, Buch, LOD-/Pose-/Bindungswechsel oder
unbekannte Geometrie verwerfen die aktuelle Zeile statt spaeter abzuspielen.

Noch keine CPU-/GPU-/Koop-/Sicht-/Soundabnahme, kein lokaler Build oder Test.
Pflicht: echte V8/V9/V10 Host-Sicht auf Gast in allen Original-LOD und bei
aktueller Koerperhaltung, Kontakt/air/dry/blocked/deny/neue Bindung, echte
lokale Szene-/Schnee- und Schwimm-/Sitzwechsel, sichtbare kurze Wolke ohne
Clipping, keine falschen Treffer und kein extra Pool/Audio.
