# E255 - aktueller originaler Rauch nach Transform-/Visibility-Propagation

Quellstand, keine Compiler-, CPU-/GPU-/Sichtabnahme. Derselbe vorhandene
E255-LivingNature-Owner entscheidet die eigentliche lokale Original-Rauchpose
und deren Sichtbarkeit nur mit bestehendem E248-Status, wirklicher gepaarter
Schornstein-Frostfreigabe und aktuellem Wetter. Keine neuen GLBs, Partikel,
AnimationPlayer, Weltuhr, Lichtquelle oder Spiellogik.

Die native LivingNature-Phase arbeitet bereits im PostUpdate nach der
normalen Scene-/Transform-Propagation. Der vorherige lokale Transform-/
Visibility-Schreibpfad konnte deshalb bis zum naechsten Propagationsschritt
einen alten gerenderten Rauchzustand behalten. Nur die bereits original
validierten `Rauch_0..3`-Nodes mit ihren jeweils exakt einem echten
`SmokePrimitive` und unveraendertem `SceneContactTag::Ignore` erhalten nun
aus dem aktuellen tatsaechlichen Root-Eltern-`GlobalTransform` plus ihrer
tatsaechlichen Node- und Mesh-`Transform` eine neue GlobalTransform-Paarung.
Keine approximierte Geometrie, kein generisches erneutes Propagieren, keine
Baum- oder sonstige Kollisionsgeometrie. Sichtbarkeit der beiden tatsaechlichen
Entities folgt derselben heutigen geerbten Parent-Sichtbarkeit; das vorhandene
originale Primitive muss explizit geerbt oder verborgen sein. Alle vier
Komponenten werden vor der Mutation geprueft, ungueltige/erzwungen sichtbare
Fremd-Komponenten ergeben keinen neuen Rauch.

Beim bisherigen Restore-/Owner-/Frost-/LOD-/Scene-Verlustpfad werden ausser
dem ausschliesslich die zwei beweislich eigenen Original-Entities noch im
selben Frame propagated Hidden gesetzt. Die lokale Originalpose wird nur
zurueckgesetzt, wenn sie noch der vorige eigene Wert ist. Legitimer fremder
Animationstransform bleibt erhalten. Wenn das aktuelle exakte Paar nicht
mehr nachweisbar ist, keine fremden Nodes schreiben. Das bestehende
Binding/Restore ist unveraendert die einzige Bewegungsentscheidung;
vorhandene Staub-/Schnee-, Frost- und Lichtbesitzer bleiben getrennt.

Nativer Anschluss: im bestehenden PostUpdate nach tatsaechlicher
Transform-/Visibility-Propagation, `native_object_scene` und
`NativeBookVisibilityReady` vor `VisibilitySystems::CheckVisibility`.
Beim expliziten Normalprofil wird der tatsaechlich aktuelle bereits
bestaetigte stationaere HD-Foot-Stamp verwendet (kein zweiter Sweep), beim
Gast die aktuelle tatsaechliche Session/Kamera/Objektfreigabe. Solo/Host
lesen ausschliesslich ihren bestehenden Story-Owner; Gast liest jetzt nur
`guest_story_view`, der vom Bridge-Owner bereits gegen authentifizierten
aktuellen Binding-/Source-Frontier geprueft wird. Fehlende/alte Story gibt
keine Habitability und keinen Rauch, auch bei freiem Schornstein. Bei
Sichtbarkeitsverlust wird der bestehende Clear-/Restore-Pfad sofort benutzt.
E250/E255-Sichtprobe: stehen, bewegen/Rebase,
letztes reales Schornsteinstueck entfernen, warmes Dorf, Verlust/Rejoin/LOD,
Menue, Reduce Motion, echter fremder AnimationPlayer, gleicher Frame kein
Ghost-Puff, Alpha/Pose korrekt, keinerlei veraenderte Dach-/Baum-/Tool-Hits.
