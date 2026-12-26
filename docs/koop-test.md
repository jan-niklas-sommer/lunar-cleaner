# Erster Koop-Test

[Zur Game-Design-Spec](../GAME_DESIGN.md)

**Ziel** · Zwei Spieler verbinden sich von unterschiedlichen Rechnern aus, schmelzen dieselbe Eisfläche frei und sehen bei 98 % denselben Feldabschluss mit genau einer Auszahlung.

## Kleinster sinnvoller Test

- Ein Eisplanet mit zusammenhängenden Hexagonen, davon mindestens zwei direkt nebeneinander erreichbar.
- Ein Handwerkzeug pro Person, zunächst der Atem. Für den Test kann der erste Kauf bereits erledigt sein.
- Sichtbare Schmelzspuren, erkennbare Feldgrenzen und die Position des Mitspielers.
- Anzeigen für das aktuelle Feld, den Gesamtfortschritt, das Geld und den nächsten Abschlussbonus.
- Ein Host und ein beitretender Spieler. Der Host kann dieselbe Fläche auch allein bearbeiten.

Für diesen Test genügen einheitliches Eis und ein einfacher Boden darunter. Weitere Werkzeuge, ein ausgebauter Shop, Fahrzeuge, Versorgungsnetze, Automatisierung und Geschichte kommen später.

## Gemeinsamer Spielstand

**Vorschlag** · Der Host verwaltet die Eisfläche, den Stand jedes Hexagons, die Zahl der Abschlüsse und das Konto. Der Gast überträgt, wo und wann er sein Werkzeug einsetzt. Der Host berechnet die neu aufgetaute Fläche beider Spieler zusammen und verteilt die Änderungen. So kann selbst bei zwei Treffern auf derselben Stelle nur einmal Geld entstehen.

Beim Beitritt erhält der Gast den aktuellen Stand. Bei einer Unterbrechung endet der Werkzeugeinsatz des Gasts. Der Host kann weiterspielen. Nach der Rückkehr erhält der Gast den inzwischen erreichten Stand. Speichern über das Ende einer Sitzung hinaus ist eine spätere Entscheidung.

## Verbindung über Cloudflare

**Vorschlag für zwei private Testrechner** · Eine WebSocket-Verbindung über einen Cloudflare Quick Tunnel. Auf dem Host läuft der Spielserver lokal. Nur der Host startet zusätzlich `cloudflared`. Der Gast gibt die temporäre Adresse im Spiel ein und verbindet sich über `wss://`. Der Tunnel transportiert die Nachrichten. Die Spiellogik und der Spielstand bleiben beim Host.

Ein [Quick Tunnel](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/) braucht keine eigene Domain. Die Adresse wechselt bei jedem Neustart und ist grundsätzlich öffentlich erreichbar. Für den privaten Test sollte das Spiel deshalb einen kurzlebigen Einladungscode prüfen und genau einen Gast zulassen. Cloudflare unterstützt [WebSockets](https://developers.cloudflare.com/network/websockets/). Für abgebrochene Verbindungen braucht das Spiel einen Wiedereinstieg.

Der Test soll zeigen, ob die Schmelzspur beim Mitspieler flüssig genug ankommt. Die Verbindungstechnik für eine spätere Veröffentlichung bleibt offen. Im aktuellen Projekt sind weder Spielserver noch Tunnel eingerichtet.

## Prüffälle für die spätere Stabilisierung

Diese Liste beschreibt das gewünschte Verhalten. Bis kurz vor Feature Complete gilt die [schlanke Arbeitsweise](../AGENTS.md). Die Liste muss während der Entwicklung nicht bei jeder Änderung abgearbeitet werden.

| Versuch | Erwartetes Ergebnis |
| --- | --- |
| Beide bearbeiten verschiedene Stellen. | Beide Spuren sind auf beiden Rechnern sichtbar. Beide neuen Flächen zählen. |
| Beide treffen gleichzeitig dieselbe Stelle. | Die tatsächlich freigelegte Fläche wird nur einmal bezahlt. |
| Ein Spieler setzt sein Werkzeug auf freiem Boden ein. | Weder Fortschritt noch Geld ändern sich. |
| Feld A steht bei 97,99 %. | A bleibt offen, auch wenn eine gerundete Anzeige schon 98 % ergeben würde. |
| A erreicht genau 98 % oder springt direkt darüber. | Nur A wird zu 100 % frei. Ein unberührtes Nachbarfeld B bei 97,99 % bleibt bei 97,99 %. |
| Beide schließen A im selben Moment ab. | Ein Bonus, ein neues abgeschlossenes Feld und genau eine Erhöhung des nächsten Bonus. |
| A und B werden gleichzeitig durch direkte Treffer fertig. | Zwei aufeinanderfolgende Bonuswerte werden bezahlt. Der Zähler steigt um zwei. |
| Der Gast tritt später bei oder verbindet sich erneut. | Aufgetauter Boden, Kontostand und nächster Bonus stimmen überein. Alte Erträge werden nicht erneut gutgeschrieben. |
| Das letzte Hexagon wird abgeschlossen. | Beide sehen 100 % Planetenfortschritt und die letzte Auszahlung. |

## Was aus dem alten Projekt bleibt

Die alte Mondvorschau wurde zu einem einfachen Blockout für den Eisplaneten zurückgebaut. Die folgende Übersicht dokumentiert die Auswahl.

| Grundlage | Entscheidung | Warum |
| --- | --- | --- |
| Rust, Bevy, Sternenhimmel, Farbpalette und prozedurales Rauschen | Behalten | Damit lassen sich Weltraum, Eis und Untergrund darstellen. |
| Freiflugkamera und Licht | Als Testhilfe weiterverwenden | Die eigentliche Spielersteuerung und Perspektive sind noch offen. |
| Höhenkarten von Mond und Erde, Apollo-Region, Erde am Himmel | Entfernt | Der Blockout kommt mit einer einfachen Kugel aus. |
| Verschiebung des Weltursprungs | Behalten | Damit bleibt die Freiflugkamera auch bei großen Planeten nahe am Koordinatenursprung. |
| Staubbehälter, Verkaufsdepot, Lieferketten für Staub und feste Mondkartengröße | Gestrichen | Die automatische Flächenvergütung ersetzt diese Wirtschaft. Leitungen haben eine neue Aufgabe bei der Fahrzeugversorgung. |
| Aus der beigefügten Analyse von *NO Asteroids* | Werkzeugwechsel, gemeinsame Fortschritte und spätere Automatisierung übernehmen | Der Nutzen einer neuen Anschaffung soll sich beim Spielen zeigen. |
| Erzhandel, Sauerstofflimit, Frachtverlust und 90-Tage-Frist | Für den ersten Entwurf weglassen | Der erste Test konzentriert sich auf das gemeinsame Freischmelzen und die Feldabschlüsse. |

**Hinweis zur Kugelform** · Auf einem üblichen [ikosaedrischen Hexagonraster](https://h3geo.org/docs/core-library/overview/) gibt es zwölf fünfeckige Sonderflächen. Für einen ersten Test können die Spieler auf einem zusammenhängenden Bereich aus regulären Sechsecken starten. Für die vollständige Kugel ist noch zu entscheiden, wie diese Stellen dargestellt werden. Sie ändern die 98-%-Regel nicht.
