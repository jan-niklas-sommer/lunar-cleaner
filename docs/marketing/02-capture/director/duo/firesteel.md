# Feuerstein an der Fischerhütte

Die zusätzliche Regie in `firesteel.rs` und `firesteel/catalog.rs` gilt für eine frische, bezahlte V12-Partie aus zwei lokalen Prozessen auf dem Spielstand `546b4eb0`. Der Host blickt mit seinen beiden Handschuhen auf den anderen Spieler. Beide Aufnahmen bleiben an die normale Fußkamera gebunden. Der Gast sieht den Host aus der Gegenrichtung. Ein zweiter vollständiger Körper im Bild oder ein eigener Gastkauf lässt sich daraus nicht ableiten.

## Aufnahme

Am externen Drehplatz mit dem passenden, getrennt gebauten Regiewerkzeug und einem neuen Namen starten. Für eine erste Sichtung den letzten Wert hinter `--frames` von 1 auf 5 erhöhen.

```text
python -B <Aufnahmeordner>/pair.py <neuer-name> --exe <regiebau> --compact --clean --mood apricot-evening --resolution 1920 1080 --frames 1050 3000 1 --max 3500 --fps 30 --setting ON_SLATE 1 --setting DUO_FIRESTEEL 1
```

Ohne `DUO_FIRESTEEL` bleibt der vorhandene Ablauf für Host und Gast aktiv. Die zusätzliche Regie braucht keine Kameratabelle, keinen Vorlauf per Laufrezept und keinen Spielstand. Der Fokus des unsichtbaren Host-Fensters im Aufnahmeprogramm erlaubt die normale Werkzeugdarstellung. Das Feldbuch bleibt während der Bestellung eingeblendet. Vorlauf und Menü ausschließlich intern sichten. Es werden weder Einladungsansichten noch private Verbindungsdaten für den Schnitt benötigt.

## Aktionen und Grenzen

1. Beide Clients bestimmen aus der gemeinsamen Startposition selbstständig die Hütte, treten auseinander und gehen in sechs Abschnitten auf getrennten Spuren in ihre Richtung. Beide nutzen den Atem. Leere Dateien im jeweils neuen privaten Synchronisationsordner dienen nur der zeitlichen Abstimmung.
2. Nach dem letzten Atemzug warten beide. Der Host öffnet das Feldbuch, wählt die Werkbank und blättert bis zum lokalisierten Namen und Preis von Feuerstein und Stahl. Die Regie aktiviert nur eindeutig sichtbare, bedienbare Schaltflächen. Der Klick auf Bestellen erfolgt einmalig bei ausreichendem Guthaben. Bei fehlendem Angebot, Zeitüberschreitung oder unbestätigter Zahlung endet der Versuch.
3. Der Host vergleicht Kaufpreis, Änderung der Ausgaben, Guthabendifferenz und unveränderte Auftaufläche. Zusätzlich müssen Besitz und Auswahl von `feuerstock` bestätigt sein. Nach dem Schließen des Feldbuchs prüft er das geladene Originalwerkzeug und beide eingeblendeten Handschuhknoten derselben Halterung. Das Spiel erzeugt sie aus `models/e226/feuerstock_lod0.glb` und `models/player/hand_{l,r}.glb`. Ein aktiver Szenenknoten allein belegt weder freie Sicht noch die Bildqualität.
4. Ab `DUO START` benutzt der Host sein Werkzeug auf der nächsten Spur. Der Gast sieht zum Host. Beide gehen anschließend zur Hütte, treten für die erste Gegenüberstellung auseinander und wechseln seitlich den Blickwinkel. Unbegehbare seitliche Ziele entfallen. Die Originaleingaben für Weg, Blick und Wärme laufen durch die vorhandene lokale Eingabewarteschlange. Die tatsächliche Zeit kann durch Laden und gegenseitiges Warten steigen.

Im Hostprotokoll `DUO REVIEW`, `DUO ORDER`, `DUO PURCHASE` und `DUO RIG` prüfen. Für beide Perspektiven die eigenen Zeitmarken `DUO TAKE` verwenden. Der Schlag liegt in `strike`, der erste ruhige Blick in `doorway` und der zweite in `window`. Die geplanten Zeitpunkte ab gemeinsamer Startmarke sind ungefähr 0, 11,3 und 17,3 Sekunden. Mit `DUO CHECK` bei `earned` und `final` Welt, Frostfläche, Maske und Sequenz vergleichen. Positive Spielquittungen beider Personen vor dem Kauf und des Hosts danach im unabhängigen Zahlungsprotokoll prüfen. Nur der Host führt im direkten V12-Profil das Guthaben.

Für E319 ein einzelnes natives Hostbild auf freie Sicht der Hände, lesbare Silhouette des Gastes, Beschnitt, Bildfehler und private Anzeigen überprüfen. Die Gastansicht ist ein getrennter Gegenblick. Eine Montage beider Ansichten zu einem vermeintlichen Einzelbild ist ausgeschlossen.

## Archivkontrolle

Ab `02-capture` im Quellenpaket mit beiden archivierten Rollen ausführen.

```text
python -B check/test_firesteel.py -v
python -B check/firesteel.py <Medien>/02-capture/raw <neuer-name>
python -B check/firesteel.py <Medien>/02-capture/raw <neuer-name> --frame <Hostbildnummer> --out <neue-datei.json>
```

`host.cue_samples` und `guest.cue_samples` nennen die Bildnummern mit passendem Beobachtungszeitpunkt je lokalem Client. Für die strengere Einzelbildprüfung akzeptiert `--frame` nur eine dieser Hostnummern. Die Prüfung gleicht beide Spielerpositionen bei den gemeinsamen Haltepunkten ab, ordnet die zusätzlichen Ausgaben dem bestätigten Kauf zu und kontrolliert Bildgröße und SHA-256 der erfassten Stichproben. Eingeblendete Szenenknoten sind der zuletzt im Spiel gemeldete Zustand vor dem nächsten Eingabeschritt. Die tatsächliche Darstellung einschließlich Verdeckung und Beleuchtung muss am Bild beurteilt werden. Die Vorabtests verwenden nur künstliche Daten im Arbeitsspeicher.
