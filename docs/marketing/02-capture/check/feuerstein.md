# E311 · Einzelbildnachweis für E319

Für die Galerie eignet sich `zwei12-host/f-0002520.png`. Das Originalbild aus der Spielerperspektive zeigt die eigenen orangefarbenen Ärmel und beide Hände mit Feuerstein und Stahl. Gegenüber steht der Gast im lila Parka. Die offene Tür links gibt den Blick auf das Feuer frei. Ein Teil der Stiefel verschwindet hinter der linken Hand. `zwei12-guest/f-0002220.png` zeigt den Host aus der Gegenrichtung. Beide Bilder sind frei von erkennbaren Debugtexten, Privatcodes und zusätzlicher Werbeschrift. Das Gegenbild bleibt separat.

## Reproduzieren

Der interne Medienordner enthält `02-capture/pruefung/feuerstein/README.md` mit relativen Links zu den Originalen und `zwei12.json` mit den Ergebnissen des Prüfers. Beide Befehle im Verzeichnis `check` ausführen. Der Prüfer benötigt den archivierten Rohbildordner als erstes Argument.

```text
python -B test_firesteel.py -v
python -B firesteel.py <Medien>/02-capture/raw zwei12 --frame 2520 --out <neue-datei.json>
```

[Regie und Aufnahmeweg](../director/duo/firesteel.md) · [Prüfer](firesteel.py) · [Negativtests](test_firesteel.py)

| Bezug | Nachweis |
| --- | --- |
| Spielcode | `546b4eb0593f4ee735841e65fee639b0b3eb05a2` mit der getrennten internen Regiefassung `funke` und den im Build-Manifest ausgewiesenen Anpassungen |
| Aufnahme | Zwei lokale V12-Prozesse, frischer Start, Seed 42, originale Wald-Assetbank, `apricot-evening`, keine Kameraschiene |
| Format | 1.920 × 1.080. Host 340 PNGs von 1050 bis 2745, Gast 283 PNGs von 1050 bis 2460. Jeweils jedes fünfte Anwendungsbild bei 30 Schritten je Sekunde |
| Auswahl | 2.355.851 Byte. SHA-256 `0c7d13d5970d8f78dcb9e23b94a65645f3b2d3ed16d0afffc4d2be9a6df4cd0a` |
| Bericht | SHA-256 `4e2b838b05c1d30a33ef4cf162395a23c52ee00466835d59f8c6b43635a09c53` |

## Messung und Sichtung

Der Host bestätigte 30 positive Atemaktionen für sich und 13 für den Gast. Bei Sequenz 60 standen 0,4289744841 m² zu Buche. Hostbild 2065 zeigt im realen Katalog das Werkzeug und 0,30 € Spielpreis. Die Eingabe erfolgte bei 2084. Der Host bestätigte die Buchung und Auswahl bei 2106 mit einem Guthabenwechsel von 0,428974484 auf 0,128974484. Der Prüfer berücksichtigt die bereits bei Spielbeginn verbuchte Atemausstattung separat.

Der erste Messwert für die Handschuhe direkt nach dem Menü bei 2108 war noch negativ. Ab der gemeinsamen Startmarke zeigen die geprüften Hostmessungen die geladene Originalhalterung samt beiden Handschuhen. Auf Bild 2130 sind außerdem die zweite Figur und der Hang zu sehen. Bei 2185 ist ein kleiner Funke im Schlag zu erkennen. Acht bezahlte Schläge von 2161 bis 2217 erbrachten zusammen 0,1140624213 m². Beide Rollen endeten bei Sequenz 68 mit 0,5430369054 m² und gleicher Frostprüfsumme.

Der Prüfer vergleicht die wechselseitigen Positionen direkt in den beobachteten Bildern beider Einstellungen. Die Fensteraufnahme 2700 mit Gegenblick 2400 betont das Abendlicht, verdeckt aber mehr von den Beinen. Bezogen auf die jeweilige Startmarke liegen die Gastansichten 14 Anwendungsbilder später. Diese ruhigen Aufstellungen liefern einen Gegenblick zur gleichen Szene. Ein durchgehender synchroner Film, die Übertragung der Werkzeugdarstellung auf die Gegenfigur und ein eigener Kauf durch den Gast sind daraus nicht ableitbar.

Geprüft sind die zwei Ereignisfolgen und die Bildlisten im versiegelten Archiv. Der Prüfer hasht die fünf ausgewiesenen Originalstichproben neu. Die Bildentscheidung beruht auf separater Sichtung. Die Verbindung lief lokal auf einem Rechner. Eine Produkt- oder Veröffentlichungsfreigabe entsteht daraus nicht.
