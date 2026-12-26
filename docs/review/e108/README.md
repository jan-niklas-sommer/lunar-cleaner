# E108: Freigelegte Küste — Implementierung und Prüfplan

**Status:** Implementiert, integrierter Spielnachweis noch ausstehend. Die einzelnen
Review-Szenen sind getrennt von normalen Spielständen. Kein Abnahmestempel aus
reinen Quellcode- oder Geometrietests.

## Entscheidung aus E91

Die lokal verfügbare, in E91 geprüfte Version
[bevy-planet-engine 0.1.1](https://docs.rs/bevy-planet-engine/0.1.1/bevy_planet_engine/)
bleibt ein optionaler Vergleich, nicht der Produktionsrenderer. In ihrem
veröffentlichten Source-Archiv definiert `src/ocean.rs` `MODES = 64`; die
Radius-Skalierung in `World::ocean` begrenzt Wasser auf **20.000 bis
20.000.000 m**. Unser eingefrorenes Profil ist auf der kleinen Kugel
mit Radius 2.000 m und lokal unregelmäßig freigelegten Säulen bemessen.
`src/plugin.rs` erstellt daneben eigene Kugel- und Atmosphärenhüllen.
Beides wäre ohne weiteren Adapter nicht die pro tatsächlicher Säule
begrenzte Wassergeometrie des laufenden Spiels. Die höhere Kostenmessung
in [E91](../../planet-engine-vergleich.md) betrifft Reliefabfragen, **nicht**
einen gemessenen Wasser- oder Atmosphären-Framevergleich.

Wir importieren deshalb keine zweite Planeten-/Atmosphärenszene und keine
Ozeansimulation. Beibehaltung der bestehenden Licht-/Atmosphärenumgebung,
lokales transparentes Material mit PBR-Licht, begrenzten, körperfesten
Normalenwellen und Tiefentönung. Keine geometrische Wellenbewegung oder
Reflexions-/Refraction-Kopie. Feiner Schaum nur nahe der positiven
Wassertiefengrenze. Reduzierte Bewegung deaktiviert die Zeitkomponente.

## Reale Spielregeln

- Wasserhöhe aus eingefrorener `relief.kueste_hoehe_m`. Wasserberechtigung
  ausschließlich `remaining_m == 0`, kein Material, tatsächlicher
  Außenradius gleich Bodenradius, Boden unter Wasserhöhe, außerhalb des
  geschützten Startkorridors. Ein einziger verbleibender Millimeter
  verhindert Wasser. Diese Abfrage nutzen auch E104/E107 (Landvegetation)
  und E109 (Ford, Hover- und Flugauflage).
- Wassermeshes folgen sichtbaren Revisionen der tatsächlichen E99
  Patch-/Feldbesitzer. Partielle Meshes kommen ausschließlich aus bereits
  als FINISHED gespeicherten Regionen und der exakten gültigen Zellmaske.
  Vollendung eines Felds ersetzt dessen lokale Patchwasser durch einen
  begrenzten Feld-Fächer, nicht durch eine weitere Kugel.
  Maximal zwei teilweise und ein abgeschlossenes Feldmesh pro Frame,
  insgesamt 96 nahe Patches/24 vollständige Felder/650 m Sichtbereich,
  kein globaler Scan. Schutzbereich und Feldränder werden geometrisch
  beschnitten, die Oberfläche bleibt transparent und ohne Schattenwerfer.
- Spieler laufen auf dem tatsächlichen signed Grund. Wasser ist kein
  zusätzlicher Collider, keine Schwimmphysik, keine Schadensmechanik.
  HUD unterscheidet Waten und untergetauchte Augen; am Boden zurück zum
  Ufer gehen. Werkzeugstrahlen, Wärme und Auszahlung bleiben unabhängig.
- Lokaler Dampf aus neuem, **bestätigtem direktem** Materialabtrag an E110s
  tatsächlichen Kontaktzellen (Volumenbeleg, keine Dev-/Rest-/Replay-
  Effekte, kein expliziter Atemtreffer). Kurze, sparsam platzierte
  Ablaufspur nur über durchgängig bereits freigelegten trockenen Boden
  bergab; weder Partikelmasse noch neues Wasser, Abtrag, Auszahlung
  oder Kollision. Max. 28 lokale kurzlebige Effekte, zwei pro Burst,
  Dampf/Spur nicht außerhalb der Nahzone. Keine extra Tonquelle.

## Technische Tests / tatsächliche Szenen

Quelltests: Wasserberechtigung, trockener Starter, letzter Millimeter,
submerged/wading/dry, Geometrie eines einzelnen freigelegten Zellrechtecks,
trockene/protektierte Geometrie, Runoff-Freigabe. Die feste Seed-42-Prüfszene
sucht eine tatsächlich erzeugte Küstenquerung und prüft vorab, dass die
Säulen noch Eis enthalten; der echte Review-Lauf verwendet ausschließlich
das echte geprüfte `VolumeRound.process` mit einem ausdrücklich
beschleunigten Setup-Hitzeangebot (kein reguläres Balancing).

| Review-Case | Im normalen Binary zu beobachten |
| --- | --- |
| `volume:coast` | Augenhöhe an echter freigelegter Küste, sichtbarer Wasser-/Bodenübergang, Eisrand vorhanden |
| `volume:coast:light` | identischer Seed/Abtrag/Blick bei 12° warmem Streiflicht anstatt 46° |
| `volume:coast:walk` | echter Host-Walk aus untergetauchter Pose über Waten zurück auf trockenen Boden, kein Positionsreset unterwegs |
| `volume:coast:flight` | echte Käufe, Absprung und gehaltene Jetpack-Aktion, Blick auf dieselbe Küste aus der Luft |
| `volume:coast:steam` | normal gekauftes/ausgewähltes fiktives Spielwerkzeug, echte Host-Wärmetreffer am verbleibenden Eis, neuer Volumenbeleg und lokale FX |

Logs nennen Beleg, freigelegtes Volumen und reale gemessene Tiefen,
Restdicke der Eiskante, signed Fußradius, Statusübergänge, Wasser-/FX-
Entity-Peak, Schub und neue **Gameplay**-Volumen nach dem beschleunigten
Setup. Die Szenen steuern Host-Aktionen automatisiert; sie sind keine
Behauptung über physische Tastatureingaben oder externen Koop.
Screenshot-Sequenzen und visuelle Beurteilung folgen nach zentralem Build;
Quelltests allein genügen nicht. Fehlende Abschnitte offen lassen.

