# Ein grünes Herz im Schnee

Die Spielfigur geht auf eine verschneite Wiese neben dem Dorfweg. Mit dem im Feldbuch bezahlten Sturmfeuerzeug schmilzt sie erst die Außenkante eines Herzens, dann die Mitte. Das letzte Bild zeigt den echten freigelegten Rasen im Schatten eines Astes. Die helle Schneefläche bleibt ringsum bestehen.

Die [zweite Fassung](../ernte-herzspur/) nutzt den sonnigeren Rasen desselben Feldes. Dort geht die Figur **beide Bögen von unten nach oben** ab. Die letzten Schritte lösen die Schneebrücke in der Mitte. Durch die tiefere Kerbe bleibt die Form auch im kleinen Vorschaubild erkennbar.

## Erste Fassung

[controls.tsv](controls.tsv) enthält die tatsächlichen Schritte und 15 kurze Wärmebefehle. Mit der regulären Schleichgeschwindigkeit erreicht die Figur nach 422 aktiven Bildern den ersten Punkt. Die Wärmetipps beginnen bei aktivem Bild 456. Die [Kamera](rail.tsv) bewegt sich leicht abwärts.

Die Basiseinstellungen für den [Starter](../../launch.py) sind bei allen hier verknüpften Varianten identisch. Der externe Stamm `$film` enthält den verifizierten Filmstand `korn` zu `546b4eb0593f4ee735841e65fee639b0b3eb05a2` und die regulären Compact-Solo-Originale `wald`. Diese Quelle ist vom früheren Industrieprofil getrennt.

```powershell
$start = "docs/marketing/02-capture/launch.py"
$scenes = "docs/marketing/02-capture/scenes"
$options = @("--root", $film, "--exe", "korn", "--compact", "--slot-copy", "first02", "--mode", "rail", "--fps", "30", "--clean", "--mood", "clear-ice-day", "--setting", "CROUCH", "1")
python $start herzhoch @options --recipe "$scenes/ernte-herz" --resolution 1080 1920 --frames 471 681 1 --max 699
python $start herzquer @options --recipe "$scenes/ernte-herzfahrt" --resolution 1920 1080 --frames 474 624 1 --max 640
python $start herzpaar @options --recipe "$scenes/ernte-herzbild" --resolution 3840 2160 --frames 480 600 120 --max 620
```

[Herzfahrt](../ernte-herzfahrt/rail.tsv) legt die vier Sekunden der eigentlichen Bewegung auf die Dateibilder 480 bis 599. [Herzbild](../ernte-herzbild/rail.tsv) behält für 480 und 600 identische Kameraposition, Ziel und Brennweite. [Herzort](../ernte-herzort/rail.tsv) beginnt tiefer und hebt den Blickpunkt an. Alle drei Varianten übernehmen dieselbe [Spielereingabe](controls.tsv). [Herzlicht](../ernte-herzlicht/) nutzt eine eigene Figurbewegung auf einem benachbarten Dreieck.

## Tatsächliche Quittungen

Die Sichtung `herz01` und die 211 hochformatigen Vollbilder `herz02` stimmen in allen 14 wirksamen Treffern überein. Das Spiel hat die Fläche zwischen den Dateibildern 509 und 578 von 11,709399427 auf 11,981531855 m² erhöht. Das Guthaben stieg von 0,009399427 auf 0,281531855, die Ausgaben blieben bei 11,71. Der letzte geplante Tipp erbrachte auf bereits freier Fläche keine zusätzliche Quittung.

| Dateibilder | Sichtbare Veränderung |
| --- | --- |
| 504 | Unberührter Schnee an dieser Stelle |
| 509 bis 536 | Linker Bogen und Herzspitze |
| 542 bis 563 | Rechte Flanke und Kerbe |
| 568 bis 578 | Die Mitte öffnet sich |
| ab 588 | Fertige grüne Fläche mit natürlichem, leicht gewelltem Rand |

Die Originalprotokolle und die gleichnamigen Aufnahmeordner mit `take.json` bleiben im externen Stamm. Der SHA-256-Wert des kopierten Spielstands beträgt jeweils `18a5022cd39c93e03f09d151d54423511cd63a4349482bc0d1e9d46e2f8f9414`. Die Szene erhält eine eigene Kopie, ohne das Ergebnis über die Quelle zu speichern.

| Protokoll | SHA-256 |
| --- | --- |
| `logs/herz01.log` | `9c3251587cbf8115b8937951af579dc8fca975a33930a1813a5620ea67fa37f7` |
| `logs/herz02.log` | `88388fdcfb0ee84487aa571d096e0d6d4412aa9acb6815f15af801481151a6f3` |
| `logs/herz03.log` | `aa71e7b911526859b388a15eecd5b56fa4ef1298d33e5f47d07889e8ac330bb2` |
| `logs/herz04.log` | `f5a11f98ff30fb898e560006ca816102375735b08e8877f30f5ed347b9146cea` |
| `logs/herz05.log` | `67d2c0570c2271530678d1e0605117e747aa23a9f8d8983a3f90d58c8c6b8b56` |
| `logs/herz06.log` | `ec6083c88465699c92d723486aef3b88fb51f48ec3f2f6697c1939032c6a3375` |

Der zusätzliche Blick vom Dorf `herzort01` zeigt zu Beginn drei verschneite Hütten über der Kuppe. In Dateibild 510 liegt die erste kleine Öffnung im Schnee und die Hütten sind bereits aus dem Blick gewandert. Für diese Probe gelten die Basiseinstellungen der ersten Fassung mit `--recipe "$scenes/ernte-herzort" --resolution 960 540 --frames 480 630 6 --max 644`. Die SHA-256-Prüfsumme des Protokolls `logs/herzort01.log` ist `c5e46da4e0cc23f1c1483d463126e962f628e161fc6521ea892b709907f5d7c2`.

Die [unbewegte Kamera](../ernte-herzbild/rail.tsv) hat für `herz04` zwei Originalbilder mit 3.840 × 2.160 Pixeln aufgenommen. Die Quelldateien liegen unter `captures/herz04` und tragen die folgenden SHA-256-Prüfsummen.

| Bild | SHA-256 |
| --- | --- |
| `f-0000480.png` | `ccb0c624ad2b452786fa5a65563bb5ba89e73e2475f380aba831669c83d286a6` |
| `f-0000600.png` | `7328e83f30e898230b6fe63c17fd0db81fd2435add0790c1e70501ec6d51d3b3` |

`herz05` zeigt die gleiche Folge mit der [bewegten Kamera](../ernte-herzfahrt/rail.tsv) in 151 Vollbildern mit 1.920 × 1.080 Pixeln. In beiden Läufen bestätigt das Spiel dieselben 14 wirksamen Kontakte wie bei `herz01`. Der [Versuch im Licht](../ernte-herzlicht/controls.tsv) ergab in `herz03` zwar 17 bestätigte Kontakte, das Bild zeigte jedoch eine breite linke Schulter und eine flache Einkerbung. Für `herz06` blieben Beleuchtung und Stelle erhalten. Die Figur folgte einer anderen Spur.

## Sichtprüfung und Konturmessung

Für jede Variante wurde das echte Dateibild 630 im Format 540 × 960 verglichen. Das [Messskript](bildkontur.ps1) liest die unveränderten PNGs unter Windows und gibt ausschließlich Zahlen aus.

```powershell
foreach ($take in @("herz01", "herz03", "herz06")) {
    $take
    & "$scenes/ernte-herz/bildkontur.ps1" "$film/captures/$take/f-0000630.png"
}
```

| Aufnahme | Spiegeldeckung | Höhenunterschied der Bögen | Tiefe der Kerbe |
| --- | ---: | ---: | ---: |
| herz01 | 94,8 % | 3,8 % | 14,2 % |
| herz03 | 92,6 % | 6,4 % | 10,0 % |
| herz06 | 97,4 % | 1,2 % | 19,6 % |

Ein Pixel zählt zur grünen Fläche, wenn der Grünwert über dem Rotwert und mindestens zwölf Stufen über dem Blauwert liegt. Das Skript spiegelt die erfassten Zeilen um eine senkrechte Achse und sucht die größte Überlappung in der Nähe der geometrischen Mitte. Die Deckung ist der gemeinsame Anteil der beiden Flächen. Der Höhenunterschied der höchsten Punkte links und rechts sowie der Abstand vom niedrigeren Bogen bis zum Grund der mittleren Kerbe beziehen sich jeweils auf die Gesamthöhe der grünen Fläche. Das Verfahren eignet sich nur für freistehendes Grün auf Schnee mit vergleichbarer Beleuchtung. Bei breiteren Bildern wird das Raster gröber abgetastet. Die Konturwerte dienen dem Bildvergleich und messen keine freigeschmolzenen Quadratmeter.
