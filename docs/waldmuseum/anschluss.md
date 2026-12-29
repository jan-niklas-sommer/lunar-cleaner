# Übergabe des Waldmuseums an Lasses Dot

**Branch** [feature/waldmuseum](https://github.com/jan-niklas-sommer/lunar-cleaner/tree/feature/waldmuseum)

**Basis** `054a04f8c56d0b20c93645d45f7ea7d29c81b1ef` von `origin/main`

**Feature-Commit** [b8cec5e42172cf3b0c0bedeb512ef5702b9dfd6e](https://github.com/jan-niklas-sommer/lunar-cleaner/commit/b8cec5e42172cf3b0c0bedeb512ef5702b9dfd6e)

**Zustand** Eigenständiger, spielbarer Feature-Branch. Keine Registrierung in `main` und keine Ticketfreigabe. Die endgültige Spitze steht in der Übergabenachricht und ist über `git ls-remote --heads origin refs/heads/feature/waldmuseum` abfragbar.

Der [Koordinationskanal](../koordination/README.md) erlaubt nur den jeweiligen Hauptagenten, ihre eigene Teamdatei zu bearbeiten. Diese externe Lieferung geht deshalb über Lasse. Keine Reservierung, Nachricht oder Quittung im Namen eines anderen Teams. Die betroffenen Pfade stehen im [Dateiverzeichnis](dateien.txt), die Messungen und ausstehenden Prüfungen im [Prüfprotokoll](abnahme.md).

## Was übernommen werden kann

| Pfad | Inhalt |
| --- | --- |
| [src/forest_planet/museum](../../src/forest_planet/museum/) | Erzeugung, E249-Anschluss, Darstellung, Lunex-Buch, Vitrine, Tests und die getrennte Nahansicht unter `demo/` |
| [examples/forest_planet_museum.rs](../../examples/forest_planet_museum.rs) | Von Cargo entdeckter Einstieg mit den vorhandenen Waldplanet-Modulen |
| [assets/museum](../../assets/museum/) | Freistellungen, Buchgrafik und zwei vorberechnete Höhenhüllen pro Familie |
| [art/waldmuseum](../../art/waldmuseum/) | Bearbeitbare SVGs, Herkunft und reproduzierbare Exporte |
| [tools/waldmuseum](../../tools/waldmuseum/) | Hüllen aus der Originalgeometrie erzeugen und prüfen, Aufnahmeprotokolle validieren |
| [docs/waldmuseum](./) | Anleitung, Integration, Bild- und Filmbelege, Messprotokolle |

Die [Konzeptzuordnung](../waldplanet-konzeptregal.md) führt auf [E199](../../tickets/E199.md), [E200](../../tickets/E200.md) und [E201](../../tickets/E201.md). Weiterverwendet werden die Definitionen der sieben Familien, ihre Maße und Silhouetten, die Trennung von Objekt und Untergrund sowie der einmalige gemeinsame Sammlungsanspruch. Die alte Volumen- und Tiefenlogik wird weder gestartet noch kompiliert. Es gibt keine Änderungen an den reservierten Discovery-Dateien, an E245, E247, E249, E268, Eingabe, Save, Ledger, Cargo, Balancing oder Ticketstatus.

## Aufruf aus dem Waldplaneten

Der Spieleinstieg bindet ausschließlich `src/forest_planet/museum/mod.rs` als `museum` neben den schon vorhandenen Waldplanet-Modulen ein. Die Nahansicht wird nur vom Beispiel eingebunden. Die Tests des Museums benötigen im Spieleinstieg auch `global_story_settings`, wie im Beispiel eingebunden. Die gemeinsame Sitzung bleibt im Besitz von [GlobalSessionBridge](../../src/forest_planet/global_session_bridge.rs).

1. Beim Erzeugen der Welt werden die aktiven TOML-Werte und die dazugehörigen Masken einmal mit `MuseumProfile::load(asset_root)` gelesen. Beim Paket mit getrennter Kunstquelle stattdessen `MuseumProfile::from_sources(art_root, toml_text)` aufrufen. Der Host legt den gültigen Stand für diese Welt fest.
2. `MuseumCase::for_session` mit dem aktiven Terrain, Layout und gegebenenfalls dem echten `NormalHomebasePlan` aufrufen. `CatalogueSource::NewWorld` ist nur für eine neu angelegte Solo- oder Hostwelt bestimmt. Die zurückgegebene Kennung ist über `case.catalog().key().value()` lesbar.
3. Bei Gast, Laden und Wiederanmeldung die zuvor vom Weltbesitzer festgelegte Kennung mit `CatalogueSource::Frozen(CatalogueKey::from_value(key))` vorgeben. Die Bindung prüft die vollständige vorhandene Waldwelt-Identität, Rolle und Kataloggleichheit. Der Katalogschlüssel ist eine Versionskennung ohne Sicherheitsfunktion. Bis zum bestätigten Empfang der Gastoberfläche bleibt die Sammlung losgelöst. Bei Rollen-, Profil-, Welt- oder Sitzungswechsel die Ressource neu anlegen.
4. Im Pfad `NativeSessionPlay::update_history` nach dem echten Tick `case.sync(&bridge, Some(&tick.session))?` aufrufen. Das Ergebnis enthält den Darstellungszustand und optionale lokale Bergungsanimationen. Bei `refresh_resident_frost` oder einem vollständig ersetzten Zustand `case.sync(&bridge, None)?` verwenden. Bei Trennung oder Ersatz laufende Animationen verwerfen und die sichtbaren Hüllen aktualisieren.
5. Die vorhandenen synchronen Zusatzquellen für Fahrzeuge und Automatisierung können `case.observe(read.after, read.delta)?` direkt beim bestätigten `ExternalGroundRead` aufrufen. Die Stellen liegen in [forest_session_fleet.rs](../../examples/support/forest_session_fleet.rs) und [forest_session_industry_scene.rs](../../examples/support/forest_session_industry_scene.rs). Die verbundenen Fahrzeuge und Roboter wurden in diesem Branch nicht gestartet.
6. In der produktiven Darstellung nur die tatsächlich im Sichtbereich liegenden Positionen aus `case.catalog().sites()` einhängen. `site.transform(active_frame)` bei jedem Wechsel des lokalen Ursprungs neu auf den gemeinsamen Elternknoten anwenden. Den GLB aus `site.id.family.model()` auf Szene 0 unter diesem Knoten laden und mit `site.bind` versehen. Die Hülle aus `Drape::load(..., false)` liegt über der vorhandenen E245-Schneedecke. `true` ergänzt nur für die Nahansicht einen Hintergrund. Beim Freilegen `mesh(confirmed, 1.)` aus dem bestätigten Frost aktualisieren. Beim Anheben `Specimen::pose` und die Hülle mit `1. - display::ease(t)` synchron halten. Nach dem Laden eines geborgenen Stücks direkt die Endlage verwenden. Keine zusätzliche feste Geometrie in den Boden schreiben.
7. Am bestehenden Lunex-Einstieg einmal `MuseumBookPlugin` registrieren und genau eine aktive Kamera mit `BookCamera` markieren. Die optionale `VitrinePlugin` benötigt eine freie Renderebene. Der Beispielwert gilt nur für die Probe. Sitzungsaktualisierung vor `SyncJournal`, Buchbedienung danach und vor `PrepareVitrine` einordnen. Der Eingabebesitzer schickt `Journal::show`, `navigate` und `Vitrine::rotate`. `Journal::hit` und `on_plate` erwarten logische Pixel nach Division durch `UiScale`. Beim Öffnen die lokalen Heiz- und Bewegungsaktionen unterdrücken. Nach dem Schließen erst auf eine neue Eingabe reagieren. Der Partner und die Sitzung laufen weiter.

### Eigenschaften der Daten

- `FindId` enthält Seed, stabilen Dorfknoten, Familie und Platz innerhalb der Familie. Die Kontur hat 256 × 256 gewichtete Proben. Jede Probe wird mit den lokalen X- und Z-Achsen der Originalzeichnung in die echte Frostzelle projiziert. Der Rückwärtsindex verbindet geänderte Kacheln mit betroffenen Fundorten.
- `Frei = 1 − Σ(Alpha × Zellfrost) / Σ(Alpha × Vollfrost)`. Die Grenze wird vor jeder Anzeige-Rundung angewendet. Der letzte bestätigte Wärmepuls, der die Grenze erreicht, ist die Bergung. Laden, wiederholte Zustellungen, Gastwünsche, Kamerafahrten und eine Auswahl im Buch erzeugen keine zusätzliche Zahlung.
- `MuseumCase::sync` verwendet `confirmed_direct_receipts` als Hinweis auf geänderte Kacheln und liest den bestätigten Zustand am Frame-Ende. Es schreibt keinem Spieler den Fund zu. Der Gast verarbeitet die vorhandenen `Full`-, `ChangedKeys`- und `Unchanged`-Meldungen. Die lokal projizierte Sammlung lässt sich jederzeit vollständig verwerfen.
- Der Katalog ist an das unveränderliche Profil der aktuellen Welt gebunden. Die Lösung setzt monoton schwindenden Frost voraus. Bei einem Rücksprung verlangt sie einen vollständigen, validierten Austausch. Eine neue Spielregel für erneutes Einfrieren oder dauerhaften Transfer in eine spätere Welt bräuchte eine gesondert abgestimmte Speicherung.

### Quellen und Paket

Die [Cozy-Originale](../../art/claude-cozy/discoveries/README.md) werden mit ihren eigenen `masken/*_silhouette.png` und `*_lod0.glb` als untrennbares Paar geladen. `art://` verweist im Beispiel auf `art/`. Die relativen Texturpfade der GLBs müssen erhalten bleiben. Hinzu kommen `assets/museum/`, Fira Sans mit [Lizenz](../../assets/fonts/FiraSans-License.txt), das bestehende Homebase-Symbol und die normalen Werkzeug- und Pflanzenquellen. [caps.py](../../tools/waldmuseum/caps.py) liest die Originaldreiecke mit dem vorhandenen [E200-Prüfer](../../assets/studio/discoveries/verify_models.py) und vergleicht die Dateien mit dem Cozy-Manifest. Jede DRP2-Datei enthält die obere Hülle des vollständigen Modells und des ortsfesten Untergrunds. Die beiden Felder sind grafische Höhen in Millimetern. Sie definieren weder Eisvorrat noch Vergütung.

## Vor einer Freigabe

- Kernteam und Dot müssen die Kennung und das dazugehörige Profil an die bestehende Welterstellung und Gästeübergabe binden. Bis zur abgestimmten Übergabe dürfen alte Slots nicht ungeprüft mit einem neuen Katalog interpretiert werden. Der Beispielslot ist durch die Kennung getrennt. Es wurden keine Felder in gemeinsamen Formaten reserviert.
- Im aktiven Spieleinstieg sind Streaming, Sichtbarkeit, echte Festkörper vor dem Ziel, Freilegung aus der Egoansicht und Rückkehr in die Heimat noch gemeinsam zu prüfen. Die Nahansicht benutzt eine eigene Ansicht des existierenden Geländes. Ihre Sprungsteuerung, Auswahl des Sandbox-Werkzeugs und dekorative Zusatzpflanzen gehören nicht in die Produktion.
- `--normal-homebase` fragt denselben optionalen E268-Plan wie der Spieleinstieg an. Am geprüften Basisstand lehnt der Plan die Kombination aus Hof und Seitenflügeln ab. Es gibt keinen Ersatzstandort. Diese Kombination bleibt offen.
- E250 umfasst die gemeinsame Probe auf zwei Rechnern, Speichern und Wiedereinstieg im integrierten Spiel, reale Werkzeuge und Maschinen, Bedienung über das endgültige Feldbuch, Bildrate und den vorhandenen Tonmix. Der Film dieser Lieferung ist stumm.
