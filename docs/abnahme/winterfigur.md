# Abnahme Winterfigur und Handschuhe

Stand 28.12.2026, Branch `feature/art-figur`. Auftrag direkt vom Projektinhaber, Modell und Handschuhe dort freigegeben.

| Bereich | Ergebnis | Beleg |
| --- | --- | --- |
| Waldplanet, Ich-Hände | Prüfstrecke `FOREST_TOOL_REVIEW=day` mit allen 13 Werkzeugen, kein Renderfehler. Fach um den Griff, Zeigefinger am Abzug, Daumen geschlossen. | [Spielbilder](../../art/claude-cozy/figur/review/spiel_waldplanet.jpg) |
| Hauptprogramm | Szenen `tool-partner:flammenwerfer`, `tool-partner:feuerstock`, `jetpack:partner`, `tool:grosser_flammenwerfer`, `vehicle:g_klasse`, `vehicle:raumschiff` ohne Fehler. | [Spielbilder](../../art/claude-cozy/figur/review/spiel_hauptprogramm.jpg) |
| Ärmelbund | Befund des Auftraggebers: Pelz stieß bei abgewinkelter Hand durch den Ärmel. Der Unterarm führt jetzt zum Handgelenk in der Ärmelöffnung (`grip::tool_arm`), steiler Blick wird an der Figur gedämpft. Sechs Haltungen gesichtet, kein Durchstoßen. | [Haltungen](../../art/claude-cozy/figur/review/aermelbund.jpg), [Vorher/Nachher](../../art/claude-cozy/figur/review/vorher_nachher.jpg), vom Auftraggeber freigegeben |
| Fahrersitz | Alle fünf Kabinen mit derselben Armrechnung wie im Spiel gerendert. Kein Durchstoßen von Dach oder Tür, Hände am Lenkrad. | [Kabinen](../../art/claude-cozy/figur/review/kabinen.jpg) |
| Detailstufen | 132.000, 52.000 und 16.000 Dreiecke, Wechsel bei 9 und 30 m. | [Stufen](../../art/claude-cozy/figur/review/detailstufen.jpg) |
| Koop-Geste | Handflächenpunkt 0,0 mm versetzt, 39 mm Luft am Körper, 10 mm an den Ich-Händen, verlangt sind 4. | `handschuh.py::freiraum` |

Offen: Koop-Geste und Gastfarben der Ich-Hände in einer echten Runde auf zwei Rechnern, Fahrer im Spiel aus der Nähe durch den Mitspieler gesehen, Leistungsvergleich auf identischer Hardware. Der Waldplanet zeigt bisher nur die Host-Farben. Playtest-Feedback ausstehend.
