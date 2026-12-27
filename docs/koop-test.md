# Erster Koop-Test

[Zur Game-Design-Spec](../GAME_DESIGN.md)

**Ziel** · Zwei Spieler verbinden sich von unterschiedlichen Rechnern aus, schmelzen dieselbe Eisfläche frei und sehen bei 98 % denselben Feldabschluss mit genau einer Auszahlung.

## Erster Durchlauf: zwei Fenster auf einem Rechner

Voraussetzung ist ein **integrierter Build** mit Sitzungsmenü, Transport, Spielabgleich und Spielmechaniken. Ein alter Build ohne Menü eignet sich nicht. Beide Instanzen mit derselben Spielversion starten. Der Projektordner enthält `assets/balancing.toml`. Bei einer EXE in einem separaten Build-Ordner zuerst in den Projektordner wechseln. Der Shader- und Balancing-Pfad wird automatisch aus diesem Ordner bestimmt.

1. Spiel öffnen, im Menü unter **Hosten** den Standardport `7777` lassen und **Runde hosten** wählen. Falls der Port belegt ist, `0` für einen freien Port eintragen. Im laufenden Spiel **Esc** drücken. Unter **Einladung** stehen der tatsächlich gebundene Port und der aktuelle Code. Das Pausenmenü schließt den Host nicht.
2. Dieselbe EXE ein zweites Mal starten. Unter **Beitreten** als Adresse `127.0.0.1:7777` (bei Port `0` den angezeigten Port einsetzen) und den Code eintragen. Auf **Beitreten** klicken. **Kein Tunnel, keine Installation und keine Portfreigabe nötig.** Der Gast erhält den aktuellen Stand. Am Host über **Weiter** ins Spiel zurückkehren.
3. Auf nahes Eis zielen und mit der linken Maustaste arbeiten. Mit **WASD** den Standort wechseln. Zuerst an verschiedenen, dann an derselben Stelle arbeiten: Auf beiden Seiten sollen dieselben neuen Flächen und derselbe Kontostand erscheinen. Bereits freier Boden darf kein zweites Mal Geld bringen. Bei zwei Fenstern kann man Eingaben abwechselnd prüfen; echte gleichzeitige Bedienung separat testen.
4. Wiedereinstieg: Nur der Gast verlässt die Runde über **Esc → Runde verlassen**. Der Host arbeitet weiter. Als Gast erneut beitreten; falls nötig am Host **Neue Einladung** wählen. Fläche, Konto, Werkzeuge, Bauten und Fahrzeugzustände mit dem Host vergleichen. Nach dem Wiederbeitritt einen weiteren regulären Kauf versuchen.

**Optionaler Kurztest für den Feldabschluss:** Nur in einer ausdrücklich markierten **isolierten Testwelt** (`tools/test_world.ps1`, `-Kind demo`, eigener `LOCALAPPDATA`/`APPDATA`/`XDG_DATA_HOME` im Root; siehe [E234](abnahme/E234.md)) den Host mit `--host 7777 --demo` starten (alternativ `EISPLANET_DEMO=1` beim markierten Demo-Host). Für den lokalen Gast ein zweites markiertes Review-Profil und keinen öffentlichen Tunnel verwenden. Das Startfeld wird für die Vorführung in begrenzten geometrischen Treffern bis innerhalb eines Atemimpulses vor die 98-%-Schwelle vorbereitet. Den Startblick zunächst nicht verändern und dann auf den reservierten Eisfleck hauchen; es ist **kein** Nachweis für die reguläre Kauf- und Fortschrittskurve. Reiner Solo-Start: `--solo`. Direkter lokaler Beitritt: `--join 127.0.0.1:7777 CODE` (`CODE` ersetzen). Für eine normale Runde `--demo` und die Umgebungsvariable weglassen.

## Zweiter Rechner: optional und nur auf Wunsch des Hosts

Der Spielserver bindet an die **Loopback-Adresse** des Hosts. `127.0.0.1` auf einem anderen Rechner meint den Gast selbst; auch die LAN-IP des Hosts ersetzt hier keinen Tunnel. Der lokale Test oben ist **kein** Internet- oder Zwei-Rechner-Test.

- Auf dem Host muss für diesen Weg `cloudflared` installiert sein (unter Windows z. B. `winget install Cloudflare.cloudflared`). Ohne das Programm funktionieren Solo und der Test mit zwei lokalen Fenstern weiter.
- Im Host-Menü unter **Esc → Einladung → Tunnel starten** warten, bis die **HTTPS-Adresse** angezeigt wird. Adresse und aktuellen Code nur privat an den vorgesehenen Mitspieler geben. **Beides kopieren** ist auf Windows möglich. Der Gast startet dieselbe Spielversion, fügt die Adresse und den Code ein und klickt auf **Beitreten**. Der Transport wandelt HTTPS in WSS um. Ein Gast gleichzeitig.
- Ein [Quick Tunnel](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/) veröffentlicht vorübergehend diesen lokalen Spielport unter einer externen Adresse. Die Adresse nicht öffentlich posten. Bei einer Fehlermeldung Port, Version und Code prüfen; ggf. **Neue Einladung**, im Gastmenü erneut verbinden. Nach Tunnel-Neustart auch die neue Adresse verwenden.
- **Tunnel stoppen** beendet den vom Spiel gestarteten Tunnel. **Runde verlassen** beendet die Sitzung; der Gast kann danach nicht weiter am Hoststand spielen. Der Test setzt keinen dauerhaften Spielstand voraus.

## Prüfnachweis

Die vorhergehenden Schritte sind eine **Anleitung mit Soll-Ergebnissen**. Die automatisierte lokale Abnahme ist separat unten dokumentiert. Ein kompletter Zwei-Rechner-Durchlauf über einen öffentlichen Tunnel ist nicht bestätigt. Für einen tatsächlichen Test Commit, Plattformen, Modus (Solo / zwei lokale Instanzen / zwei Rechner), beobachtetes Ergebnis und Abweichungen notieren. Keine Einladungscodes oder aktiven Tunneladressen ins Protokoll übernehmen.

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
| Freiflugkamera und Licht | Als Testhilfe weiterverwenden | Im Spiel ist der Freiflug ein Entwicklungsmodus (F9), kein Ersatz für die normale Steuerung. |
| Höhenkarten von Mond und Erde, Apollo-Region, Erde am Himmel | Entfernt | Der Blockout kommt mit einer einfachen Kugel aus. |
| Verschiebung des Weltursprungs | Behalten | Damit bleibt die Freiflugkamera auch bei großen Planeten nahe am Koordinatenursprung. |
| Staubbehälter, Verkaufsdepot, Lieferketten für Staub und feste Mondkartengröße | Gestrichen | Die automatische Flächenvergütung ersetzt diese Wirtschaft. Leitungen haben eine neue Aufgabe bei der Fahrzeugversorgung. |
| Aus der beigefügten Analyse von *NO Asteroids* | Werkzeugwechsel, gemeinsame Fortschritte und spätere Automatisierung übernehmen | Der Nutzen einer neuen Anschaffung soll sich beim Spielen zeigen. |
| Erzhandel, Sauerstofflimit, Frachtverlust und 90-Tage-Frist | Für den ersten Entwurf weglassen | Der erste Test konzentriert sich auf das gemeinsame Freischmelzen und die Feldabschlüsse. |

**Hinweis zur Kugelform** · Auf einem üblichen [ikosaedrischen Hexagonraster](https://h3geo.org/docs/core-library/overview/) gibt es zwölf fünfeckige Sonderflächen. Für einen ersten Test können die Spieler auf einem zusammenhängenden Bereich aus regulären Sechsecken starten. Für die vollständige Kugel ist noch zu entscheiden, wie diese Stellen dargestellt werden. Sie ändern die 98-%-Regel nicht.

## Ergebnis des lokalen Integrationslaufs (26.12.2026)

- Vollständiger Build unter Windows mit Bevy 0.20 erfolgreich; 42 Unit-Tests bestanden, zwei bewusst übersprungen (externer Zertifikatstest und Zeitmessung).
- Solo-Start und GPU-Pipeline ohne Fehler im Protokoll. Host und Gast über localhost: Der Gast hat den Snapshot erfolgreich übernommen; nach Beenden und erneutem Start des Gasts mit demselben Einladungscode wurde erneut ein Snapshot übernommen. Beide Prozesse blieben aktiv, keine Fehler im Laufzeitprotokoll.
- Kein öffentlicher Tunnel gestartet. Zu diesem Stand standen das gleichzeitige manuelle Auftauen eines Feldes, der vollständige Ausbaupfad und der Test auf zwei physischen Rechnern noch aus. Die spätere E13-Automatikprüfung ist im folgenden Abschnitt dokumentiert.

## Automatisierte Feldabnahme (E13, 26.12.2026)

Im Projektordner ausführen:

```powershell
cargo test --offline erster_koop_feldabschluss_und_wiedereinstieg -- --nocapture
```

Der Test lief erfolgreich (**1 bestanden, 0 fehlgeschlagen**, 0,73 s reine Testlaufzeit, Windows). Er öffnet einen freien Loopback-Port auf 127.0.0.1 und baut mit dem wirklichen Einladungscode eine WebSocket-Verbindung zwischen zwei unabhängigen, fensterlosen Bevy-Welten auf. Es laufen die produktiven Sitzungs-, Atem-, Eis- und Kontosysteme sowie die Host-/Gast-Snapshot- und Deltalogik. Für den schnellen Test wird ausschließlich die laufende Runde in-memory verkleinert; die reguläre `assets/balancing.toml` bleibt unverändert.

- Erster Host-Atemzug über die normale Outbox erzeugt neue Eiszellen. Fläche und Geld kommen beim Gast per Delta an.
- Für die deterministische Gleichzeitigkeit wird die echte über das Netz eingegangene Gast-Atemaktion im selben Host-Tick auch als Host-Aktion eingespeist. Beide treffen dieselbe Stelle; die bezahlte Fläche entspricht der geometrischen Vereinigung und kein Zellanteil wird doppelt vergütet. Wiederholte Atemzüge auf freiem Boden bringen nichts.
- Vorzustand knapp unter 98 % durch echte geometrische Treffer in der normalen Tick-Kette hergestellt. Der nächste simultane Atemzug schließt genau ein Feld ab; der Abschlussbonus und dessen Steigerung erfolgen einmal, und der bereits angetaute Nachbar bleibt unverändert.
- Gast meldet sich ab. Host arbeitet allein weiter. Erneuter Beitritt mit Einladung führt über einen echten Snapshot zum identischen Eis- und Kontostand einschließlich Bonus, ohne erneute Auszahlung.

Das ist eine automatische Abnahme der gemeinsamen Spielmechanik und lokalen Netzverbindung, keine manuelle Maus-/Tastatur- oder Bildprüfung. Der lokale Fensterstart und Wiedereintritt wurden zusätzlich im vorherigen Integrationslauf geprüft. Ein **echter Test auf zwei physischen Rechnern über den öffentlichen Tunnel ist weiterhin nicht durchgeführt**; diese externe Prüfung bleibt offen.

Der zusätzliche Standardwerte-Test `demo_bleibt_mit_standardwerten_einen_atemzug_vor_abschluss` bestand: 19 Vorbereitungsticks (rund 55 ms reine CPU-Testlaufzeit), weder Nachbarfeld noch reservierter Atemfleck wurden angetaut, danach genau ein Abschluss durch den ersten Atemzug. Das ist keine Messung der gesamten Bild-/Startzeit.
