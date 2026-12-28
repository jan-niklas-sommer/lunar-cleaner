# E246 · Bewohnbares Blockhüttendorf

![Dorf am Abend, bewohnt](review/dorf_bewohnt.jpg)

Sechs Blockhäuser, Scheune, Schuppen und 18 Dorfdetails, vollständig durch Python erzeugt. Texturen kommen aus [../texturen](../texturen/README.md). Pfade, SHA-256, Dreiecke, Clips, Anker und Türen stehen im [Manifest](manifest.json).

## Dateien je Modell

| Datei | Inhalt |
| --- | --- |
| `<name>_lod0/1/2.glb` | schneefreies Modell mit leeren Frostankern |
| `<name>_frost_lod0/1/2.glb` | nur Schnee, Fenstereis und Eiszapfen, gleiche Knotennamen und Lagen |
| `daten/<name>.json` | Collider, Türen und Laufziele |

Beide GLBs an dieselbe Transformation hängen. Gleiche LOD-Stufe verwenden.

## Maße

- Meter, +X rechts, +Y oben, Vorderseite −Z. `Root` liegt in der Bodenmitte auf Geländehöhe.
- Häuser: Fußboden und Veranda 0,36 m über Gelände, zwei Stufen zu 0,18 m. Fundamente reichen 0,95 m unter das Gelände, damit Hanglagen keine Lücke zeigen.
- Scheune und Schuppen: Boden 0,12 m über Gelände.
- Module: `zaun` 2,0 m entlang X, Abschluss mit `zaun_pfosten`. `steg` 2,0 m entlang Z. `veranda_modul` im 3,0-m-Raster an eine Wand bei z = +0,95 m.

## Frost

- `Frost_*` ist eine Schneelage oder Fenstereis, `Eiszapfen_*` ein Zapfen. Der Ursprung liegt am Untergrund beziehungsweise am Befestigungspunkt.
- Jeder Knoten zieht sich zurück, wenn nur seine lokale **Y-Skalierung** auf 0 geht. Bei Eiszapfen ist die Ausgangsskala bereits die Länge, deshalb den vorhandenen Wert multiplizieren.
- `extras` nennt `frost`, `dicke_m` oder `laenge_m`, `radius_m` und `schmelzachse`.
- Eine flächenlokale Maske auf dem Material geht ebenso. Schnee benutzt das Material `Snow`, Eis `Ice`.

## Bewohnt und unbewohnt

| | Unbewohnt | Bewohnt |
| --- | --- | --- |
| Materialien `Lamp`, `Lamp_Fenster`, `Glow` | Emission 0 | Emission wie im GLB |
| Knoten `Kaminfeuer`, `Rauch*` | ausblenden | zeigen |
| Anker `Licht_*` | aus | Punktlicht nach `farbe` und `reichweite_m` |
| Clip `Leben` (12 s, Schleife) | anhalten | Rauch, Feuer, Laternen, Wetterfahne, Wäsche |

## Türen und Kollision

- Clip `Tuer` öffnet in 0,65 s, Scheunen- und Schuppentore in 1,1 s. Rückwärts abspielen zum Schließen. `Anker_Haustuer` markiert den Bedienpunkt.
- `kaesten` = `[x0, x1, y0, y1, z0, z1]`, `zylinder` = `[x, z, r, y0, y1]`. Türblatt = `[a0, a1, h0, h1]` ab Gelenk, Winkel in Grad um +Y. Der Türkörper muss mitdrehen.
- Das Obergeschoss von `huette_ausguck` ist nur Kulisse und als Block ausgeführt.
- Tücher, Seile, Schilder und lose Scheite haben absichtlich keinen Körper.

## Bauen und prüfen

Bauen braucht nur die Standardbibliothek. Prüfen braucht `numpy`, die Bilder zusätzlich `Pillow`, Chrome oder Edge und Netz (three.js vom CDN).

```
python -B bauen.py [filter] [--lod N]
python -B pruefen.py [filter]
python -B manifest.py              # danach mit --gleich auf bytegleichen Neubau prüfen
python -B belege.py [dorf haeuser innen details lod]
```

## Bilder

- Dorf: [bewohnt](review/dorf_bewohnt.jpg), [bewohnt am Platz](review/dorf_bewohnt_platz.jpg), [verschneit](review/dorf_verschneit.jpg), [verschneit am Platz](review/dorf_verschneit_platz.jpg), [halb geschmolzen](review/dorf_schmelze_halb.jpg)
- Vier Blickwinkel, schneefrei und verschneit: [Förster](review/huette_foerster.jpg), [Bäcker](review/huette_baecker.jpg), [Weber](review/huette_weber.jpg), [Ausguck](review/huette_ausguck.jpg), [Fischer](review/huette_fischer.jpg), [Kräuter](review/huette_kraeuter.jpg), [Scheune](review/scheune.jpg), [Schuppen](review/schuppen.jpg)
- [Innenräume](review/innen.jpg), [Dorfdetails](review/details.jpg), [LOD-Stufen](review/lod.jpg)

Die Bilder zeigen die echten GLBs in three.js. Gelände, Himmel und Licht darin sind nur Kulisse und keine Spielabnahme.
