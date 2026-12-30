# Der erste grüne Weg · Titelillustrationen

**Interne Vorabexporte vom 30.12.2026. „Eisplanet“ ist der Arbeitstitel.** Lasse hat ausschließlich diesen Stand beauftragt. Die Wortmarke lässt sich separat ausblenden. Alle Motive sind Illustrationen. Für die Spielgalerie, einen Funktionsbeleg oder eine Veröffentlichung sind sie nicht vorgesehen.

![Eine Katze entdeckt das erste Schneeglöckchen neben der frisch aufgetauten Spur.](sichtung/01-main.jpg)

## Bildentscheidung

**A · Heimweg** erzählt die Handlung schon vor dem Lesen. Der Blick geht vom hellen Punkt am Wärmewerkzeug zur Wiese, weiter über die Kurve zur Hütte und zurück zur Pfote. Der erste Entwurf zeigte eine gelbe Räumschaufel und eine zusätzliche helle Form unter dem Kinn. Die zweite Fassung übernimmt die niedrige korallrote Raupe, die kupferne Düse und das Gesicht des kleinen Arbeitsroboters von [Tafel 03](../01-creative/board-03.jpg). Unter dem Kinn bleibt die weiße Brust sichtbar. A ist das Hauptmotiv.

**Überarbeitung V3 nach Lasses Rückmeldung.** Im ersten Panorama wirkte die Katze durch die starke Nahsicht größer als die Figur und fast so groß wie das Haus. [Hauptmotiv und Header](prompts/a-heimweg-v3.json) und [Panorama](prompts/a-panorama-v3.json) zeigen sie jetzt am rechten vorderen Rand des grünen Wegs. Die Augen folgen dem Tropfen am Schneeglöckchen. Der geringelte Schwanz ragt vor den Schnee. Die erste große Silhouette ist die Figur mit dem Wärmewerkzeug. Der Eingang, der Pfad und der kleine Roboter bleiben auf einen Blick sichtbar. Die Katze ist auf beiden Platten auch mit erhobenem Schwanz niedriger als der Mensch. Bei 120 × 45 liest man die Bewegung und die orange Silhouette. Den einzelnen Tropfen erkennt man in den größeren Ansichten.

Die früheren Platten und Einstellungen bleiben im Quellenordner und unter `pruefung/v2/` erhalten. Der Wechsel der vorläufigen Wortmarke lässt sich ohne Übermalen in den Ebenen aller Kapseln vornehmen. Die beiden Filme mit der Katze blieben unverändert.

**B · Weltbogen** setzt den Maßstab und die zwei Figuren in den Vordergrund. Auf dem gebogenen Horizont ist der Wechsel zwischen weißem Wald und grünem Weg aus der Ferne lesbar. Die kleine Katze tritt hinter die gemeinsame Arbeit zurück. Die [eigenständige Vektorzeichnung](lettering/weltbogen.svg) mit 14 Bildebenen eignet sich für die Erklärung des Grundprinzips. Für die erste Begegnung bleibt der Blickkontakt in A stärker.

![Zwei Figuren am Anfang einer Spirale aus Wiese und Schnee.](lettering/weltbogen-820.png)

**C · Heimkehr** gibt der Katze den Vordergrund. Ihre angehobene Pfote und der letzte Krokus sitzen auf Augenhöhe. Das warme Türholz rahmt das Abendblau. Diese Nähe trägt das Hochformat. Der gesonderte Hintergrund **D · Tal** lässt die Bildschirmmitte frei, damit der Store-Inhalt später Ruhe hat.

![Heimkehr am Abend.](sichtung/04-vertical.jpg)

## Fünf separat geprüfte Ausgaben

Die [deutschen Steamworks-Vorgaben für Shopbilder](https://partner.steamgames.com/doc/store/assets/standard?l=german) und die [Regeln für grafische Elemente](https://partner.steamgames.com/doc/store/assets/rules?l=german) wurden am 30.12.2026 abgeglichen. Die regulären Kapseln tragen ausschließlich die Wortmarke. Die Angaben sind Pixelmaße der internen RGB-PNGs im Ordner `intern/`.

| Datei | Format | Sichtprüfung und Nacharbeit |
| --- | --- | --- |
| [01-main.png](sichtung/01-main.jpg) | 1232 × 706 | Titel auf ruhigem Himmel, Gesicht und Werkzeug mit Abstand. Den grünen Bogen bis zur Hüttentreppe nachverfolgt. |
| [02-header.png](sichtung/02-header.jpg) | 920 × 430 | Titel leicht angehoben und verkleinert. Freie Kante zum Schal geprüft. Ohren, Pfote und Blüte bleiben erhalten. |
| [03-small.png](sichtung/03-small.jpg) | 462 × 174 | Eigene Panorama-Illustration. In V1 drängten sich Schal, Schornstein und letzte Glyphe. In V3 sind Logo und Wärmewerkzeug getrennt. Auch der Eingang bleibt frei. |
| [04-vertical.png](sichtung/04-vertical.jpg) | 748 × 896 | Helle, einzeilige Wortmarke im dunklen Sturz. Unter dem Balken tiefer gesetzt. Der Austrieb hat Luft, die Pfote bleibt frei. |
| [05-background.png](sichtung/05-background.jpg) | 1438 × 810 | Eigenes leises Abendmotiv ohne Text. Warme Fenster nur am linken Rand, rechts ein schmaler Bach. |

Die Tabellenlinks öffnen verkleinerte Sichtbelege. Der Stand davor und die beiden kleinen Endansichten sind hier in Originalgröße eingebunden.

| Enger Ausschnitt V1 | Kleinere Katze V3 | Zweite Kontrollgröße |
| --- | --- | --- |
| ![V1 bei 120 × 45](sichtung/v1-120.png) | ![V3 bei 120 × 45](sichtung/03-small-120.png) | ![V3 bei 184 × 69](sichtung/03-small-184.png) |

Beide V3-Proben lassen sich als „Eisplanet“ lesen. Die gestapelte Kleinzeichnung trennt „Eis“ und „planet“. Der Keim über dem letzten Buchstaben bleibt ein Detail. Schon bei 120 Pixeln Breite lassen sich Gesicht, Figur und Richtung des Werkzeugs unterscheiden. Das Vorschaubild verspricht keine Katzensteuerung.

## Quellen, Rechte und Bearbeitung

- Grundlage sind [Brief und Referenztafeln](../01-creative/README.md), insbesondere [Wohnraum und Verhalten](../01-creative/board-02.jpg), [Quellen mit SHA-256](../01-creative/quellen.json), die Figurenübersicht `art/claude-cozy/figur/review/uebersicht.jpg` und `docs/abnahme/homebase-leben/katze.jpg` am Spielstand `546b4eb0593f4ee735841e65fee639b0b3eb05a2`. Die Vorlagen bleiben Projektmaterial.
- Die Illustrationen A, C und D wurden mit OpenAI ImageGen anhand dieser Vorlagen erzeugt. [Erste Fassung](prompts/a-heimweg.json), [Korrektur](prompts/a-heimweg-v2.json), [Panorama](prompts/a-panorama.json), [Heimkehr](prompts/c-heimkehr.json) und [Tal](prompts/d-tal.json) halten die Originalanweisungen fest. Die Präfixe `capture/` und `e310/` in den Referenzen stehen für die jeweiligen Git-Arbeitskopien. Die fertigen Platten liegen verlustfrei vor. Die Generierung ist kein deterministischer Teil des Exports.
- B und alle neun Buchstaben sind projektbezogene SVG-Pfade. Die sechs Fassungen in [lettering/](lettering/) verwenden keine Fremdschrift. „Hell“ bezeichnet helle Buchstaben auf dunklem Grund. Es gibt je eine breite, gestapelte und optisch vereinfachte Form mit transparentem Hintergrund.
- Im externen Paket liegen in `master/<Name>/` eine eigenständige SVG-Datei mit eingebetteter Originalplatte und editierbaren Pfaden, eine mehrschichtige OpenRaster-Datei und die vollständige PNG-Ansicht. Die Arbeitsfläche hat in beiden Achsen das Vierfache der Zielgröße. Die gemalten Bildteile sind Rasterplatten mit 1672 × 941, 2046 × 769 oder 1122 × 1402 Pixeln. Sie haben keine einzeln rekonstruierbaren Pinselstriche. B liegt zusätzlich als reiner Vektormaster mit 6400 × 3600 großen PNG-Ausgaben vor.
- KI-Anteil im Rechteverzeichnis mitführen. Keine Zusage zu Exklusivrechten oder einer künftigen Plattformfreigabe. Vor einer eventuellen Nutzung außerhalb der internen Prüfung den tatsächlichen Namen, zulässige Darstellung, Rechte und aktuelle Plattformvorgaben prüfen. Veröffentlichung und Anzeigen bleiben gesperrt.

## Reproduktion und Abnahme

Medienwurzel ist `F:/Eisplanet-Marketing-20261230/Eisplanet-Intern/09-key-art/`. Die [Dateiliste](manifest.json) enthält relative Pfade, Maße, Bytezahlen und SHA-256. Die Medienwurzel kann als Ganzes umziehen. Es gibt keinen externen Freigabelink.

In einer Arbeitskopie des Pakets ausführen. Für einen neuen Titel zuerst die getrennte Ebene im Master oder die Pfade in [lettering/](lettering/) ersetzen. Beschnitt, Größen und Positionen stehen in [layout.json](layout.json).

```powershell
$art = 'F:/Eisplanet-Marketing-20261230/Eisplanet-Intern/09-key-art'
python -B pruefen.py $art
python -B lettering/wortmarke.py --export "$art/lettering"
python -B lettering/weltbogen.py --export "$art/lettering"
python -B capsules.py $art --ffmpeg E:/Studio/tools/ffmpeg.exe
python -B pruefen.py $art --index
```

Geprüft mit CPython 3.11, resvg-py 0.6.0, Pillow 13 und FFmpeg. [Technische Prüfung](pruefen.py) öffnet alle PNGs, prüft eingebettete Originale, freie Titelebenen, Alpha, Zielmaße, Vorschaubilder und SHA-256. Alle fünf OpenRaster-Dateien wurden entpackt und ihre Ebenen getrennt gegen die gespeicherte Gesamtansicht gerechnet. Die mittlere absolute Abweichung lag bei höchstens 0,0020 von 255 pro RGB-Kanal. Die Sichtprüfung oben erfolgte davon getrennt.

**Abnahmeumfang** sind die vier internen Kapseln, das optionale Hintergrundmotiv, drei Entwürfe und die editierbaren Quellen. Der endgültige Spielname und öffentliche Exporte sind ausgenommen. Playtest-Feedback ausstehend.
