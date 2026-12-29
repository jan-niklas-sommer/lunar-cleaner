# Das Haus am Waldweg

In einer Wehe hinter der ersten Lichtung steckt eine Spirale. Streiche mit dem Brenner über die Schneekante. Unter der geschlossenen Decke kommt erst eine Rippe und dann die ganze Schale zum Vorschein. Der letzte nötige Wärmepuls löst die Zeitschnecke aus ihrem Bett. Im Heimatmuseum lässt sich die Fundzeichnung gegen das drehbare Original tauschen.

[Film der ersten Bergung](waldmuseum.mp4) · [Alle Zeichnungen und ihre Quellen](../../art/waldmuseum/illustrations/README.md) · [Anschluss für Lasses Dot](anschluss.md) · [Prüfprotokoll](abnahme.md)

![Das vollständige Sammlungsbuch im Wald](fundbuch.jpg)

## Spielen

Im Stammverzeichnis dieses Feature-Branches mit den Abhängigkeiten aus [Cargo.toml](../../Cargo.toml) starten.

```powershell
cargo run --locked --example forest_planet_museum
```

Die Lupe zeigt jeweils einen bereits erzeugten Fundort auf der festen Waldkugel. Zum schnellen Vergleich darf man zwischen den Orten wechseln. Die Spielprobe wählt über den vorhandenen Sandbox-Shop ein Werkzeug mit passender Reichweite. Diese beiden Erleichterungen gehören ausschließlich zum Beispiel. Der Einstieg ins Hauptspiel bleibt beim Kernteam.

| Aktion | Bedienung |
| --- | --- |
| Freilegen | Linke Maustaste halten und über das Eis streichen. Zum gezielten Nacharbeiten Leertaste halten. |
| Blickwinkel ändern | A und D drehen die Kamera um den Fund. |
| Anderen Ort betrachten | Links und rechts auf der Tastatur. Offene Stellen bleiben erhalten. |
| Museum aufschlagen | B oder Klick auf das Schild oben links. Das Buch öffnet sich im Spiel nur auf Wunsch. |
| Tafel wählen | Zeichnung oder Silhouette anklicken, links und rechts blättern. |
| Weitere Stücke einer Art | Tab, Eingabe oder „Blättern“ auf der rechten Seite. |
| Original betrachten | V oder Lupe. Mit A und D oder Ziehen auf der Abbildung drehen. Stift oder V führt zurück zur Zeichnung. |
| Zurück | B, Schließen oder Escape. Escape am Fundort beendet die Probe. |
| Sichern | Beim Loslassen, beim Bergen, beim Ortswechsel, beim Schließen und mit F5. |

Der Spielstand liegt pro Katalog unter `target/waldmuseum/museum-<Kennung>.forest-globe`. Ein frischer Start zeigt den ersten noch offenen Fund. Die Probe greift auf keinen persönlichen Slot zu. Mit `--fresh` bleibt auch der Probespielstand unberührt.

```powershell
cargo run --locked --example forest_planet_museum -- --fresh --site 9
cargo run --locked --example forest_planet_museum -- --fresh --wide --reduced-motion
```

`--site` zählt ab 1. Bei unverändertem Profil zeigt Ort 9 die Geschichte „Blaue Fäden“. `--wide` öffnet eine Ansicht mit 1720 × 720 Pixeln. `--reduced-motion` überspringt den Flug ins Buch und reicht die Einstellung an die Werkzeugdarstellung weiter.

![Ein teilweise freigelegter Fund](freilegung.jpg)

## Was im Wald liegt

Alle Positionen stehen beim Erzeugen der Welt fest. Die Reihenfolge der Familien in der TOML-Datei und die Blickrichtung verändern die Fundorte nicht. Seltenheit beschreibt den tatsächlichen Bestand der Welt. Die bevorzugte Region entsteht aus den Geländeproben der Dörfer und ihrer Lage zur Heimat. Nur eine passende trockene, freie Stelle mit tragfähigem Boden kommt infrage.

| Tafel | Stücke im geprüften Profil | Bevorzugte Lage |
| --- | ---: | --- |
| Fossil | 4 | Erster Weg am Heimatdorf, dann feuchte Wälder |
| Saurier | 2 | Trockene Waldränder |
| Wanderwald | 1 | Tiefe Täler |
| Truhe | 4 | Dörfer nahe der Heimat |
| Luftpostkapsel | 2 | Wegränder in bewegtem Gelände |
| Wetterwarte | 2 | Hoch gelegene Siedlungen |
| Sternenei | 1 | Vom Heimatdorf weit entfernte Wege |

Jede Tafel verrät anfangs nur Schatten und Suchhinweis. Die sieben Grundmotive und neun weiteren Fundgeschichten haben eigene Zeichnungen. Das Register zählt sowohl die Exponate als auch die vertretenen Arten. Die gedrehten Modelle zeigen die gemeinsamen Originalobjekte der jeweiligen Familie. Die zusätzlichen Details der Geschichten stehen in den Zeichnungen.

## Was als Bergung zählt

Jede Kontur umfasst nur das Exponat. Am Fundort bleiben Moos, Steine und Standfläche zurück. Für jedes nicht transparente Pixel der zugehörigen Maske zählt der reale Frostwert an seiner Stelle auf der Kugel. Teilweise freigelegte Ränder zählen anteilig. Eine freie Mitte genügt nicht.

Das Beispiel verwendet den vorhandenen Wert `welt.abschluss_prozent` aus [balancing.toml](../../assets/balancing.toml), hier 98 %. Ab dieser Grenze gilt der Fund automatisch als geborgen. Wer gemeinsam an zwei Seiten arbeitet, erhält denselben Eintrag. Der Sammlungsfortschritt ist die zusätzliche Belohnung. Geld, Gebietserfolge und bezahlte Fläche bleiben vollständig beim bestehenden Spiel.

Das Buch gilt für die aktuelle Waldwelt. Es lässt sich aus einem bestätigten Spielstand wiederherstellen. Eine weltenübergreifende Sammlung, individuelle Finderrechte und eine Einrichtung im begehbaren Stationsgebäude sind nicht Teil dieses Branches. Die offene Integration ist im [Übergabedokument](anschluss.md) beschrieben.
