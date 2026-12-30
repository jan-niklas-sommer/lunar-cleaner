# E311 · Woher die Spielbilder stammen

**Nur für die interne Vorabprüfung.** Eisplanet ist der vorläufige Arbeitstitel. Diese Übersicht enthält keine Zustimmung zu Veröffentlichung, Store-Einsatz, Werbung, Ausgaben oder Weitergabe einzelner Spielassets. Sie bezieht sich auf die Spielbilder. Für Musik, Spielton, Schrift der Werbetitel und Illustrationen gelten zusätzlich die Belege des jeweiligen Pakets.

Die [Motivtabelle](motive.csv) führt von 28 gesichteten Einzelbildern aus 15 Takes zur Kamerarolle, zum Build und zum Asset-Manifest. Die [Quellgruppen](gruppen.csv) verbinden diese Motive mit 39 Dateigruppen und deren lokalen Herkunftsvermerken. [Befund](befund.json) und [Übergabeindex](manifest.json) halten die Prüfung maschinenlesbar fest. Die Detailtabellen und Original-Lizenztexte liegen im Medienordner `Eisplanet-Intern/02-capture/herkunft/`. Kein Binärmodell wurde in diese Übergabe kopiert.

## Welche Asset-Bestände vorliegen

| Bank | Git-Stand der Bank | Dateien | Vergleich mit wald |
| --- | --- | ---: | --- |
| wald | `546b4eb0` | 762 | Referenz, Außenwelt und V12-Koop |
| bots | `cb182690` | 755 | 753 bytegleich, 7 fehlen, 2 geändert |
| home | `546b4eb0` | 683 | 683 bytegleich, 79 fehlen |
| v19 | `546b4eb0` mit Baumstand `0f0f728d` | 779 | 723 bytegleich, 39 ausgetauscht, 17 zusätzlich |
| frostwald | `1eaea12c` | 762 | 761 bytegleich, Bodenshader geändert |
| frost19 | `1eaea12c` mit Baumstand `0f0f728d` | 779 | 722 bytegleich, 40 ausgetauscht, 17 zusätzlich |

Die vollständigen Pins und SHA-256 der sechs unveränderten Manifeste stehen in `befund.json`. Die relativen Laufzeitpfade bilden den Vergleichsschlüssel. Die 28 ausgewählten Bilder stammen aus internen Kompatibilitäts-Builds der bisherigen Stände. Der jeweilige EXE-Hash steht in `motive.csv`. Die Bezeichnung „high“ im Darstellungsprofil allein belegt keine bestimmte Baumversion.

- **wald, bots, home und frostwald** enthalten die 44 Naturfamilien aus `art/vegetation/`. Bei bots ändern sich `balancing.toml` und `forest_preview/global_ground.wesl`. Sechs Wüsten-GLBs und ein Biomklang fehlen. Die beiden Werkbankbeispiele sind getrennte Aufnahmen aus unterschiedlichen Spielständen. Ihre Kontostände dürfen nicht zu einer fortlaufenden Buchung montiert werden.
- **home** enthält den eigenen Wohnraum. Unter anderem fehlen 18 Feldbuchdateien, die acht Dateien der Roboterbank, Versorgung, mehrere Wetter- und Materialdateien und Teile der Tonbank. Die Aufnahme mit `--gesamtprobe` ist eine separate interne Studie. Sie belegt weder eine bezahlte Runde noch ein Angebot im Store oder eine steuerbare Katzeninteraktion.
- **v19 und frost19** ersetzen acht Laub- und fünf Nadelbaumfamilien durch 39 Modellstufen aus `0f0f728d541ad001b0a14cc68d0cc58eb628e73f`. Hinzu kommen 15 relative Texturpfade, ein Gasgenerator und seine Konfiguration. Die Texturen stehen im Manifest unter `forest/texturen/`. Ihre Git-Quelle ergibt sich aus dem abweichenden Feld `source_path`. Die lokale Eigentümerentscheidung ist in `docs/abnahme/E286-tree-provenance.md` belegt. **Keines der hier gesichteten Bilder weist diesen HD-Baumstand nach.** Für entsprechende Aussagen bleibt eine native Aufnahme mit passendem Manifest offen. Beide Bänke dienen hier dem Quellenvergleich.

### Interner Aufnahmeversuch auf dem neuen Spielstand

`frostwald` und `frost19` stammen aus dem Spielstand `1eaea12cb5c6d8ac5761a8cf4fc16d8e5343c874`. Die Aufnahmeregie ist getrennt. Es liegt in dieser Auswahl noch kein zugeordneter Bildbeleg dieser Bänke vor. Die Protokolle weisen das Bereitstellen und Prüfen der lokalen Dateien nach. Ob der Spielstart gelingt, welche Geometrie sichtbar ist und ob der Ton synchron verläuft, bedarf eines eigenen Nachweises.

| Vergleich gleicher Profile | Bytegleiche Dateien | Änderung |
| --- | ---: | --- |
| `wald` → `frostwald` | 761 von 762 | `forest_preview/global_ground.wesl` |
| `v19` → `frost19` | 778 von 779 | dieselbe Shaderdatei |

Die neue Shaderfassung enthält unter anderem Bindungen für eine zweite Habitatkarte. Ihr SHA-256 lautet `42d89cb2c2ddebc44595c6e9bd0d5fe324d9f2cd20eeeb8b0486ad77683e4b19`. Parkas, Häuser, Katzenmodell, Roboter, Fahrzeuge, HUD, Schriften und Tondaten bleiben in den jeweiligen Profilpaaren bytegleich. Die Gleichheit der Audiodateien erlaubt keine Aussage über den tatsächlich ausgegebenen Mix.

In `frostwald` sind alle 762 Dateien dem neuen Pin zugeordnet. Bei `frost19` sind es 725 aus diesem Pin und die 54 gesondert belegten HD-Baumdateien aus `0f0f728d`. Der Vollabgleich prüft jede Datei gegen den Git-Baum und zusätzlich 227 beziehungsweise 229 Dateien unter `assets/` bytegenau gegen das Aufnahme-Archiv. Für die Dateien unter `art/` ist der Git-Baum maßgeblich. Eine ausgedünnte Arbeitskopie allein enthält diese Quellen nicht.

`befund.json` führt unter `banken → frostwald/frost19 → aufnahmeversuch` die Pfade, SHA-256-Werte und Ergebnisse der vier lokalen `stage-` und `verify-`Protokolle. Für jede Bank wurden jeweils 44 Naturfamilien und 132 Modellstufen, Dateizahlen, Byteumfang und Abhängigkeiten mit dem zugehörigen Bankmanifest abgeglichen. In die Übergabe gelangt kein Rohlog.

## Sichtbefund und Grenzen

| Motiv | Nachweis | Einordnung |
| --- | --- | --- |
| Schnee und erste Bodenstelle | `zwei02-host` 474/516, `zwei03-host` 480/520, `zwei05-guest` 294/341 | Jeweils dasselbe Aufnahmefenster. Der erste Frame liegt einen Takt vor dem protokollierten gemeinsamen Start und dient ausschließlich als Vergleich. Der kleine freigelegte Bereich belegt keine flächig grüne Welt. |
| Zwei Parkas | `zwei02-host` 1128 und `zwei02-guest` 942 | Beide bei +653 ab lokalem DUO START. Host sieht Gast in Violett, Gast sieht Host in Orange. Für das Banner gilt dasselbe bei +836. Die beiden Abendbilder in der Rohsicht stammen aus unterschiedlichen Momenten. |
| Ast, Zapfen und Fenster | `ast04` 294/299/387, `dach03` 225/268 | Echte Kontakte mit Vegetationsschnee ab 295 und an der Gebäudehülle bei 248 und 263. Der grüne Saum bleibt lokal. Schuppen als nächster Gebäudemittelpunkt, genaue Zuordnung des getroffenen Dreiecks offen. |
| Pilz, Wald und Giebel | `fund02` 454, `birke02` 562, `giebel02` 720 | Der Zielpunkt der Höhenkamera liegt in der XZ-Ebene 2,48 cm von der Fischerhütte entfernt. Die Distanzen zu den vier Gebäudemarken stehen in `befund.json`. Keine Ableitung der exakten Pilzart oder der aktiven Detailstufe aus einem Einzelbild. |
| Werkbank und HUD | `atem01` 982/1047/1178, `eisern08` 121/259 | Atem, Kaufoption für Feuerstein und Stahl sowie Sturmfeuerzeug im zweiten Profil. Kontostand und Geräteplakette sind native Bildbestandteile. Die Käufe stehen getrennt bei 1134 und 229 in den jeweiligen `ereignisse.txt`. Ein Preisschild allein wäre kein Kaufbeleg. |
| Katze und Kamin | `cat-wash-p02` 419 und `cat-fire-p02` 390 | Eine rote Hauskatze in zwei Posen im selben Wohnraumtyp. Ausschließlich interne Wohnraumstudie. |

In `motive.csv` bezeichnet „Rohsicht“ einen geprüften Rohframe. Die endgültige Schnittliste des jeweiligen Filmes entscheidet, welche Frames tatsächlich im Export stehen. Die Zuordnung gilt für sichtbare Motivfamilien. Ein Manifest belegt die Verfügbarkeit einer Datei. Den genauen Materialanteil eines Pixels oder die gewählte LOD-Stufe kann es allein nicht belegen.

### Haus, Tier und Dorf

Der interne Wohnraum `forest/claude/infrastructure/base/models/homebase_lod0.glb` besitzt 333 Knoten, die Clips „Leben“ und „Fortschritt“ sowie Haustür, Kamin und fünf Flammenknoten. `src/forest_planet/homebase_life.rs` bindet bei Zeile 16–19 zusätzlich `forest/claude/tiere/katze_lod0.glb`, `koerbchen_lod0.glb` und `forest/claude/effekte/kaminfeuer.png` ein. Die Katze besitzt die Clips Gehen, Stehen, Sitzen, Putzen und Schlafen. Es ist ein separates Modell mit eigenen Vertexfarben. Eine zweite Farbvariante ist hier nicht belegt.

Unter `forest/claude/villages/haeuser/` stehen Ausguck, Bäcker, Fischer, Förster, Kräuter und Weber mit je drei Modell- und Froststufen. Diese 36 GLBs bleiben vom Wohnraum getrennt. In der geprüften Außenszene protokolliert die Kamera Fischer-, Förster- und Kräuterhütte sowie Schuppen. Das externe `haus-und-katze.json` enthält die einzeln gelesenen Modell-Hashes, Knotenanzahlen, Clips und Materialverweise der Bank home.

### Roboter und erste Fahrzeugstufe

**Quellenprüfung ohne Bildbeleg in dieser Auswahl.** Die sichtbaren Gelenkmodelle der beiden Heizroboter kommen aus `models/bots/arbeitsroboter/kleiner_roboter_lod0.glb` und `grosser_roboter_lod0.glb` samt Stufen 1 und 2. `examples/support/robot_visuals.rs` legt diese Pfade fest. Die beiden Modelle direkt unter `models/bots/` sind laut `examples/support/forest_session_robots.rs` die Kontakt- und Speichergrundlage. Weitere Varianten unter `forest/claude/infrastructure/robots/` belegen keinen Einsatz. Vor einer Aussage über Automation muss ein ausgewählter Take die bezahlte Maschine und ihre tatsächliche Arbeit zeigen.

Die erste Waldflottenstufe `g_klasse` kostet im Abschnitt `[[waldflotte.tiers]]` der geprüften Stände `wald`, `bots`, `v19`, `frostwald` und `frost19` 3.600. Es ist ein Transportfahrzeug. Zugeordnet sind `models/waldflotte/front/gelaendewagen_lod{0,1,2}.glb`. Die Modellquelle nennt eine betrachtete Proportionsreferenz und eigene markenfreie Geometrie. Der im Spiel verwendete Name und etwaige Markenfragen bleiben vor öffentlicher Nutzung gesondert zu prüfen. Aus den vorhandenen Dateien folgen weder Kauf noch Fahrt noch eine Auftauleistung.

## Lokale Rechtebelege

Die Spalte `lokaler_vermerk` gibt den Wortlaut oder die Art der vorgefundenen Projektangabe zusammengefasst wieder. Die 65 Belegpfade sind in 77 unterschiedlichen Git-Fassungen mit Originalzeilen und SHA-256 in `textbelege.json` hinterlegt. Bei mehrfach belegten Fassungen nennt `gueltig_an` sämtliche zugeordneten Pins. Vier zusätzliche Textfassungen betreffen den Bodenshader, die Roboteranbindung, das HUD und das Menü. Die Dokumente liegen im Projekt unter dem angegebenen Pfad am jeweiligen Commit. Links in diesen Originalzitaten wurden nicht geöffnet.

- **Projekt.** Bei Parkas, Wohnbasis, Katze, Dörfern, Werkzeugen, Heizrobotern, Markierungen und Texturen beschreiben die lokalen Quellen eigene Formen und Verfahren. Der ältere Modellkatalog nennt Dot/Astra und Übergabe mit dem Spiel unter dessen Projektbedingungen. Das deckt keine pauschale externe Weitergabe aller Rohmodelle ab. Die HUD-Quellen zeigen die editierbaren Entwürfe und den Rasterexport. Ein separater Vertrag für diese Bildfamilien liegt dem Nachweis nicht bei.
- **CC0-1.0.** Diesen Vermerk tragen die Manifeste für Nadelbäume, Pilze, Felsen und Totholz sowie die separate Wüstenquelle. Die Laubbaumfamilie steht unter der Bezeichnung „Project-original“. Bodendecker und Sträucher sind als eigene Geometrie dokumentiert. Die Angaben der Einzelquellen gelten nicht automatisch für einen vollständigen Screenshot oder den gesonderten HD-Baumsatz.
- **SIL Open Font License 1.1.** Fira Sans Regular/Bold und Fira Mono Medium stammen laut Projekt von der Mozilla Foundation und Telefónica S.A. über `bevy_feathers` 0.20.0. Die Anbindung von Fira Sans für HUD und Feldbuch ist in den überprüften Quellständen belegt. Die drei Schriftdateien in `../fonts/` sind bytegleich mit den Modellbank-Einträgen. Die Texte dort unterscheiden sich vom Git-Original nur durch Windows-Zeilenenden. `lizenz/` bewahrt beide Lizenztexte und `QUELLE.md` genau in der Git-Fassung.
- **Offen.** Bei zusätzlichen Fahrzeugen, neuen Versorgungsteilen, einzelnen Shadern und dem alten Werkzeugatlas vor jeder neuen Bildauswahl die Einzelzuordnung und Rechtekette prüfen. Die jeweiligen Projektquellen nennen unterschiedliche Bedingungen. Für eine öffentliche Kampagne fehlen in dieser Mappe die Freigabe des Rechteinhabers für die konkrete Nutzung, die Freigabe des Titels und die Freigabe der endgültigen Motive. Der technische Abgleich erteilt keine dieser Freigaben.

## Wiederholen und prüfen

Python ab 3.11 und lokales Git genügen. Für die Vollprüfung werden der Checkout `capture` mit den drei bisherigen Git-Ständen, `frost-original` für den neuen Pin, `film-frost` oder `film-frost2` mit Originalassets, die sechs gestagten Bänke, `logs/stage-frost19.log`, `logs/stage-frostwald.log`, `logs/verify-frost19.log`, `logs/verify-frostwald.log` und die lokalen Kameraprotokolle von `dach03` und `giebel02` benötigt. Die Kameraauswertung übernimmt nur die beiden Zielpunkte und Gebäudemarken. Die externen Nachbarordner `../banken/`, `../fonts/` und `../raw/` müssen bereits vorliegen. Aus dem Quellordner dieser Datei ausführen.

```powershell
$basis = 'F:/Eisplanet-Marketing-20261230'
python -B pruefen.py --basis $basis --erstellen
python -B pruefen.py --basis $basis --pruefen
```

Der erste Aufruf erzeugt Berichte und Mediennachweis. Der zweite vergleicht alles lesend. Nach Transport im externen Ordner `02-capture/herkunft/` mit `python -B pruefen.py --paket` die internen Dateien, sechs Nachbarmanifeste, Schriftbelege und die ausgewählten Originalframes nochmals prüfen. Diese Transportprüfung benötigt weder Checkout noch Modelle.

Der Vollabgleich prüft 4.520 Dateieinträge mit 2.367.732.950 Bytes über alle sechs Bänke einschließlich wiederholter Dateien. Geprüft werden Laufzeitpfad, Länge, SHA-256, Git-Blob und die Zuordnung zum Git-Baum. Die externen Dateien `dateien.csv`, `abweichungen.csv` und `bildverweise.csv` enthalten alle Einträge, den Vergleich zu wald und 21.004 aufgelöste relative GLB-Verweise einschließlich Mehrfachnennungen. Die Prüfung umfasst die im Manifest aufgeführten Dateien. Temporäre Laufzeitdaten außerhalb dieser Liste gehören nicht zum Lieferumfang.
