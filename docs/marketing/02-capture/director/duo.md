# Zwei Spuren. Eine Hütte.

Die Aufnahme beginnt mit dem Atem des Hosts. Der Gast sieht kurz hin und macht mit. Die beiden nähern sich der Hütte auf getrennten Spuren. Beim Auftauen vor dem Haus wechseln sie sich mit dem Hinschauen ab. Zum Schluss geht der Host rückwärts und behält den Gast vor der Tür im Bild. Aus beiden Blickrichtungen muss sich dieselbe Veränderung nachvollziehen lassen.

[E311](../../../../tickets/E311.md) · [E314](../../../../tickets/E314.md) · [Eingabequelle](duo.rs) · [Leitbild](../../01-creative/README.md)

## Einbau und Aufnahme

1. Die Referenz ist der Waldplanet-Kandidat `forest_planet_global_play` auf `546b4eb0593f4ee735841e65fee639b0b3eb05a2`. Der übergeordnete Capture-Adapter bindet die Datei in einer eigenen Aufnahmekopie als `campaign::duo` ein. Sein exklusives Update ruft `duo::step(world, clock, mode)` direkt nach `native_session_input` und vor `native_session_dispatch` auf. Die App zählt `clock` von null an. Das Tempo folgt `Time.delta_secs_f64()` bei 30 Aufnahmeschritten pro Spielsekunde. Die Zeit beider Fenster kann im Betrieb unterschiedlich schnell verstreichen.
2. Für jeden Durchlauf einen neuen, leeren Ordner außerhalb von Git anlegen und beiden Kindprozessen dessen absoluten Pfad über `FILM_SYNC` übergeben. Der Adapter legt dort pro Perspektive neun leere Dateien `duo-{host|guest}-{000…008}.cue` an. Die erste reserviert die Rolle. Die folgenden bilden die gemeinsamen Schnittpunkte. Bei V12 liegen die zwei zusätzlichen Zeitmarken `009` und `010` vor `001`. Sämtliche Spielinformationen kommen aus der normalen Sitzung.
3. Zwei echte Prozesse derselben ausführbaren Datei mit identischem geprüftem Assetbestand und demselben Spielprofil einsetzen. Der Host startet unter `host` auf Loopback in einem neuen privaten Slot und schreibt eine private Einladung. Erst nach abgeschlossener Ausgabe startet der zweite Prozess unter `guest` mit der Einladung und ohne eigenen Spielstand. Nur der übergeordnete Capture-Adapter betreut Start, Aufzeichnung, Abschluss und private Dateien.
4. Für beide Perspektiven den Start mit dem jeweiligen **DUO START** verknüpfen. Auf **DUO END** in beiden Instanzen warten, bevor eine davon geschlossen wird. Für eine zweite Bildgeometrie beide Rollen mit frischem Slot, eigener Einladung und neuem Synchronordner wiederholen. Die Weltfingerabdrücke sind innerhalb derselben Sitzung zu vergleichen. Jeder neue Host erhält seine eigene Weltkennung. Private Namen, Verbindungsdaten, Zugangscodes und unverarbeitete Spielprotokolle bleiben außerhalb des Medienpakets.

## Getrennte Aufnahmeprofile

**V17 und V19 mit Original-HD-Bäumen.** Für beide Prozesse dieselbe freigegebene Größen- und Seedwahl verwenden. Der Gast bekommt eine private V2-Einladung. V17 nutzt Solarversorgung, V19 den Generator. Die E288-Slotvariablen heißen `FOREST_BOOK_COMPACT_ROBOT_POWER_V17_HOST_SLOT` und `FOREST_BOOK_COMPACT_ROBOT_POWER_V19_HOST_SLOT`. Maßgeblich sind [Startprofil und Rollen](../../../../tools/studio/build/Start-ForestCandidate.ps1), die [Feldbuchprüfung](../../../../examples/support/forest_fieldbook_session.rs) und die [Größenwahl](../../../../examples/forest_planet_global_play.rs).

**V12 mit direktem Hauch.** Dieser [bezahlte Feldbuch-Kandidat](../../../../docs/abnahme/E249-compact-network.md) verwendet die reguläre Standardvegetation ohne HD-Baumprofil, Station oder Fuhrpark. Den Profilnamen und die abweichende Assetbank in der Aufnahme und im Manifest getrennt führen. Die HD-Anforderung von E311 bleibt für diese Aufnahmen offen. Die Regie erkennt das vom Spiel aktivierte Profil an der Bridge und wählt selbst keinen Ersatz.

- Beide Prozesse verwenden den identisch bereitgestellten Assetbestand mit `--fieldbook --weather`, `FOREST_FIELDBOOK=1`, `FOREST_FIELDBOOK_COMPACT_NETWORK=1`, `FOREST_SESSION_NETWORK_SCOPE=local`, `FOREST_VISUAL_PROFILE=high` und `FOREST_WEATHER=1`. Extended, Sandbox, HD, Größenwahl, optionale Werkzeugprofile und `FOREST_SESSION_ROLE` bleiben ungesetzt.
- Nur der Host erhält `FOREST_BOOK_COMPACT_HOST_SLOT` mit der Endung `.forest-globe-compact-checkpoint` sowie `FOREST_BOOK_TICKET_OUT` für die separate Einladung. Beide Dateien frisch in einem bereits vorhandenen privaten Ordner unter dem Benutzerprofil anlegen lassen. Im geladenen Feldbuch die Host-Seite aufrufen und mit `FieldIntent::Host { port: 0 }` starten.
- Im zweiten Feldbuch die Einladungsseite `Page::Invite` aufrufen und die abgeschlossene V1-Datei per `ForestBookIntent::JoinPrivateFile { path }` übergeben. Der Gast benötigt keine lokale Größe und keinen eigenen Slot. Das Spiel prüft selbst das Profil der Einladung und den authentifizierten Beitritt.
- V12 beginnt am gemeinsamen Startpunkt. Vor Aufnahmebeginn wählen beide dieselbe freie Hüttenfront und treten auf getrennten Bahnen seitwärts. Je nach begehbarer Fläche sind es 1,50 m oder 1,15 m pro Person. Nach dem Stillstand bleiben mindestens 0,7 s für die Bestätigung der Posen. Die Regie begrenzt die Winkelbeschleunigung der Maus, beide Kameras bleiben auf echter Augenhöhe.

## Aufnahmepunkte

Die Zeiten gelten pro Einstellung ab ihrer eigenen `DUO TAKE`-Zeile. Das Modul wartet an den Übergängen auf die jeweils andere Kamera. Auch bei einer fehlenden bestätigten Pose oder einer echten Ladepause läuft die Regie nicht weiter. Für die Montage zählen die App-Frames jedes einzelnen Fensters.

| Markierung | V17 oder V19 | V12 | Blick und Aktion |
| --- | ---: | ---: | --- |
| `preroll` | 2,8 s | 3,2 s | Originalfigur und Atemwerkzeug prüfen, Bodendetail beim Host und Gegenüber beim Gast einrichten. Liegt vor dem Startsignal. |
| `first_breath` | 3,0 s | 3,6 s | Host taut am Startpunkt. Der Gast folgt nach dem ersten Blick mit eigenem Atem. |
| `lift` | 1,9 s | 2,0 s | Beide Blicke gehen von unten zur Hütte. |
| `two_paths` | ab 3,5 s | ab 3,5 s | Die Figuren trennen sich vor dem Haus bis auf rund 4,2 m Abstand. In V12 dreht der Gast beim Ankommen bereits zum Host. |
| `two_patches` | 7,0 s | 7,7 s | Erst schaut der Gast zu, später der Host. Zwei eigene Auftauspuren links und rechts vor derselben Treppe. |
| `meet` | 3,9 s | 3,9 s | Die Figuren gehen wieder aufeinander zu. Die Kamera blickt jeweils auf das Gegenüber. |
| `pull_back` | 3,5 s | 3,5 s | Der Host geht rückwärts, der Gast bleibt vor der Hütte. |
| `doorway` | 4,0 s | 4,0 s | Ruhiger Blick auf das Gegenüber und das gemeinsame Ergebnis. |

Der fertige Short hat 20–30 Sekunden. Bei längeren Rohaufnahmen den Anmarsch kürzen. Für den ersten Einstieg liefert der erste Atemzug die Aktion. Der zweite Einstieg kann mit dem Blick vom Gast auf den arbeitenden Host beginnen. Für die Schlussaufnahme die vollständige Figur und eine sichtbare Türkante im echten Kamerabild prüfen. Bei 9:16 die Hüttenansicht und die Ablesbarkeit der echten Anzeige am Zielgerät kontrollieren.

## Grenzen der Eingabe

Der Adapter liest die beiden bestätigten Körper aus [SessionHud](../../../../src/forest_planet/global_session_controls.rs), die tatsächlich geladenen [Hütten und Zugänge](../../../../src/forest_planet/preview_world_support.rs) und die [aktive Originalfigur](../../../../examples/support/forest_session_remote_player.rs). Beide Prozesse wählen aus den identischen Startpositionen dieselbe freie Hausfront. Die Wege werden vorab in kleinen Abständen auf begehbaren Untergrund geprüft. Das Spiel entscheidet bei jedem Schritt über alle Körper-, Baum- und Szenenkollisionen.

Die Regie schreibt ausschließlich die lokalen Achsen, Blickdifferenzen und die gehaltene Wärmeaktion in den vom Spiel vorbereiteten `ControlFrame.local`. Sie nutzt diesen Eingang auch für das jeweils im Hintergrund laufende Fenster. Sie ändert weder Bildzeit, Pause, Kameraobjekt, HUD, Geld, Werkzeug, Frost, Netzwerkdaten noch Körperpose. Beide Figuren bleiben aufrecht. Beim Hocken blendet die Originaldarstellung das Gegenüber aus. Die Regie bremst bei wachsendem Abstand ab 6,5 m, lässt Wärme nur unter 7,5 m zu und stoppt den Dreh bei mehr als 8,5 m Abstand. Die reguläre Näheprüfung des Hosts bleibt maßgeblich.

## Entscheiden, ob das Material trägt

- **DUO PLAN** muss für beide dasselbe Hausmodell und denselben Slot nennen. **DUO WAIT** markiert Wartezeiten auf die native Szene, die Drehmarken oder die zweite Perspektive. **DUO BLOCK** sperrt den Durchlauf. Bei `no_cabin_route` die verfügbaren Hütten prüfen, bei `missed_mark` die reale Kollision oder Bewegung prüfen. Eine verlorene Bindung beendet den Take.
- **DUO CHECK** erfasst den Stand unmittelbar vor dem nächsten Spielschritt. Beide Zeilen mit `cue=final` müssen in `world`, `seq`, `mask` und `area_m2` übereinstimmen. Bei V17 und V19 zusätzlich denselben `wallet`-Wert prüfen. Bei V12 gibt es den Kontostand nur auf dem Host. Der Gast meldet `wallet=host_only` und zeigt die tatsächlich bestätigte Fläche. `pending` bezeichnet einen fehlenden Beleg. Der Weltfingerabdruck stammt aus Epochennummer und Profil. Der Frostfingerabdruck umfasst Radius, Auflösung, alle vollständig freigelegten Morton-Intervalle sowie Schlüssel und Originalbytes aller gemischten Kacheln. Beide verwenden den Rust-Standardhasher nur für den Vergleich innerhalb desselben Builds. Für die Dateien gelten zusätzlich die SHA-256-Werte des Medienmanifests.
- **DUO WATCH** und **DUO COVERAGE** markieren im V12-Material den ersten möglichen Gegenschuss und die addierte Dauer mit aktiver Figur nahe der Blickachse. Unter 0,35 s je Perspektive sperrt die Regie den Durchlauf. Die Bildprüfung muss freie Sicht und den zeitlichen Bezug zur echten Buchung bestätigen. V12 verspricht weder einen sichtbaren Atemstrahl aus Gastperspektive noch eine synchronisierte Werkzeugdarstellung oder einen Gastkauf.
- Für jede Figur eine positive, vom Host bestätigte Buchung während `two_patches` anhand von `tick.session.confirmed_direct_receipts()` im [normalen Dispatch](../../../../examples/forest_planet_global_play.rs) sichern. Die Kontrollen vor dem Dispatch belegen allein den gemeinsamen Stand. Eine angeforderte Aktion, ein gezählter Impuls oder der Eingang eines Pakets genügt nicht als Buchungsbeleg.
- `parka=true` belegt ein aktives, eingeblendetes Originalmodell. `bearing_deg` beschreibt die Richtung zum Gegenüber relativ zur Blickachse. Sichtbarkeit, Bildbeschnitt, Geometrie, Fokus, Atemeffekt, Spielton und die gemeinsame Fortschrittsanzeige in beiden echten Bildern gesondert beurteilen. Das Spiel bindet einzelne Effekte und Ton an den Fensterfokus. Die gewünschte Tonperspektive für die Aufnahme aktiv halten und im Mix gegenhören.
- **DUO END** bestätigt, dass die Regie den Schlussblick mit zusätzlicher gemeinsamer Fläche erreicht hat. Erst die abgeglichenen Nachweise und die vollständige Sicht- und Hörprüfung entscheiden über die Verwendung. Die lokale Sitzung belegt den gefilmten Ablauf auf einem Rechner. Die Produktabnahme über zwei Rechner bleibt separat.
