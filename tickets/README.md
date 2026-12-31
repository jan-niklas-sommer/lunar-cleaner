# Eisplanet · Aufträge für parallele Entwicklung

## Neue Entwicklungsrichtung: Waldplanet (28.12.2026)

Voxel-/Volumenwelt als Produkt verworfen; nur historische Referenz, kein zweiter Spielmodus. Die [bindende Spezifikation](../docs/waldplanet.md) hat vor widersprüchlichen Altregeln Vorrang. Alte Tickets/Belege behalten ihre historischen Ergebnisse; E112, E203, E227 und E229 werden nicht automatisch fortgesetzt. Erster Zielpfad `python tools/tickets.py --ziel E247`; einziges aktives Gesamtziel E250. Standardaufruf zeigt nur das Hauptspiel. [Zuordnung aller 240 Alttickets](../docs/waldplanet-ticketmigration.md), [Konzeptregal](../docs/waldplanet-konzeptregal.md).

| Ticket | Braucht |
| --- | --- |
| [E241 · Neue Richtung und Voxel-Pause verbindlich festhalten](E241.md) | - |
| [E242 · Fester Erdplanet: deterministisches Relief und Oberflächenvertrag](E242.md) | E241 |
| [E243 · Flächiger Schneezustand und echte freigelegte Fläche](E243.md) | E241 |
| [E244 · Wald, Dörfer, Feldwege und Gewässer auf festem Relief](E244.md) | E242 |
| [E245 · Schnee, Frost und Eiszapfen sichtbar abschmelzen lassen](E245.md) | E242 E243 |
| [E246 · Claude: bewohnbares Blockhüttendorf im Cozy-Artstyle](E246.md) | E241 |
| [E247 · Spielbarer Waldplanet-Vertical-Slice statt Voxelkrater](E247.md) | E244 E245 E246 E276 E277 E278 E280 E281 |
| [E248 · Story, Siedlungs-Erwachen und flächenbasierte Progression](E248.md) | E247 |
| [E249 · Versioniertes Waldplanet-Save, Host-Deltas und Rejoin](E249.md) | E247 E248 |
| [E250 · Waldplanet: Gesamtspiel und Performance auf Referenzhardware](E250.md) | E248 E249 E256 E271 E287 E288 E289 E290 E291 E292 E293 E294 E295 E341 E342 E343 E344 E352 |

### Waldplanet · Cozy-Art-Pass und Grafik-Polishing (Auftraggeber 28.12.2026)

Nach dem ersten spielbaren Vertical Slice E247 folgen unabhängig koordinierte Grafik- und Materialpakete und ein gemeinsamer Qualitäts-/Performance-Pass E256 als Voraussetzung der finalen E250-Abnahme. Priorität: feine Material-/Nässewirkung, SSAO/Kontaktschatten und echtes warmes Feuerlicht. E247 wird nicht blockiert; E248/E249 dürfen parallel weiterentwickelt werden. Vorhandene Studio-/Claude-Bausteine wiederverwenden. Nur nach ausdrücklicher Zuteilung starten, keine neuen alten Voxel-Tickets und keine laufenden Reservierungen überschreiben.

| Ticket | Braucht |
| --- | --- |
| [E251 · Waldplanet: Materialtreue, feine Schneekristalle und dynamische Nässe](E251.md) | E247 |
| [E252 · Waldplanet: Cozy-Lighting, SSAO, Himmel und indirekte Beleuchtung](E252.md) | E247 |
| [E253 · Waldplanet: warmes Feuerlicht, Glut, Dampf und Heat-FX](E253.md) | E247 |
| [E254 · Waldplanet: stilisiertes lebendiges Wasser und Reflexionen](E254.md) | E247 |
| [E255 · Waldplanet: lebendige Natur, Wind und erwachende Cozy-Dörfer](E255.md) | E248 |
| [E256 · Waldplanet: integrierter Cozy-Grafikpass, Qualitätsprofile und Performance](E256.md) | E251 E252 E253 E254 E255 E257 E258 E259 E263 E264 |
| [E257 · Waldplanet: hochauflösende Cozy-Boden- und Wegmaterialien](E257.md) | E247 |
| [E258 · Waldplanet: natürliche Ufer, Seegrund und Terrain-Materialübergänge](E258.md) | E247 |
| [E259 · Waldplanet: Materialaudit für Natur, Dorfdetails und Infrastruktur](E259.md) | E247 E246 |
| [E260 · Waldplanet: liebevolle Hauch-, Feuerstock- und Feuerzeug-VFX](E260.md) | E247 |
| [E261 · Waldplanet: stilisierte Brenner- und Flammen-VFX](E261.md) | E247 |
| [E262 · Waldplanet: eigenständige fantastische Lava- und Plasma-VFX](E262.md) | E247 |
| [E263 · Waldplanet: gemeinsame Werkzeug-VFX-Integration und Qualitätsabnahme](E263.md) | E260 E261 E262 E253 E251 E266 E279 E280 |
| [E264 · Waldplanet: dynamisches Wetter, Blizzard-Whiteout und Schutz in Hütten](E264.md) | E247 |

### Waldplanet · Produktmigration und vollständiger Incremental-Ausbau

E247 bleibt der Vertical Slice. Nach den vorhandenen Systemverträgen folgen gebündelte Migrationen, keine Wiederaufnahme des alten Ticketgraphen. E250 ist alleiniger Vollspiel-Abnahmepunkt.

| Ticket | Braucht |
| --- | --- |
| [E265 · Waldplanet: Einziger produktiver Spielstart, Menü, HUD und Eingabe](E265.md) | E247 |
| [E266 · Waldplanet: Alle 14 Werkzeuge im flächenbasierten Hauptspiel anbinden](E266.md) | E247 |
| [E267 · Waldplanet: Fahrzeug- und Flugfortschritt auf festem Waldrelief](E267.md) | E247 E272 E273 E274 E282 E284 |
| [E268 · Waldplanet: Wald-Automation, Homebase-Infrastruktur und Versorgung](E268.md) | E247 E267 |
| [E269 · Waldplanet: Flächenwirtschaft, Forschung und vollständiger Incremental-Fortschritt](E269.md) | E248 E266 E268 |
| [E270 · Waldplanet: vollständiger Spiel-, Fahrzeug- und UI-Klang](E270.md) | E247 E267 E268 E280 E285 |
| [E271 · Waldplanet: Produktiver Waldplanet-Build, Versionsgrenzen und Release-Sicherheit](E271.md) | E265 E269 E270 E249 E256 E275 |

### Waldplanet · neues Fahrzeug-Schmelzkonzept (Auftraggeber 28.12.2026)

Bündige Frontheizer, einzigartige fiktive Schnee-Wärmegeräte an den drei Arbeitsfahrzeugen, Auto/Manuell/Aus und UFO als finale fünfte Stufe; G-Klasse nur Transport gemäß E282. E267 integriert, E275 ist zusätzlicher Abschlussgate für E271.

| Ticket | Braucht |
| --- | --- |
| [E272 · Waldplanet: Kompakte Front-Heizmodule und Fahrzeugfreiheit](E272.md) | E241 |
| [E273 · Waldplanet: Fahrzeuge: individuelle Schneeschmelzgeräte mit Automatik und Spielersteuerung](E273.md) | E247 E283 |
| [E274 · Waldplanet: UFO als finale Fahrzeugstufe statt bisherigem Raumschiff](E274.md) | E247 |
| [E275 · Waldplanet: Fahrzeug-Tiers, Arbeitsleistung und befriedigende Late-Game-Skalierung](E275.md) | E267 E269 |

### Waldplanet · konkrete Beta-Playtest-Fixes (Auftraggeber 28.12.2026, 20:44–20:45 MEZ)

Die sechs neuen Tickets sind Restbefunde des tatsächlichen Beta-Playtests, keine parallelen Neuentwicklungen. Existierende E247/E245/E263-Pakete und deren Originallösungen weiterverwenden; Board-Übergabe vor Änderungen. E247 integriert die Schnee-/Kollisions-/Steh-/Sound-/Baumfixes, E263 den Impact-Feinschliff und E270 den gemeinsamen Klang.

| Ticket | Braucht |
| --- | --- |
| [E276 · Waldplanet: Playtest-Fix: wirklich runde, glatte Schneeschmelzkonturen](E276.md) | E242 E243 |
| [E277 · Waldplanet: Playtest-Fix: präzise Modellcollider, insbesondere Homebase](E277.md) | E242 E246 |
| [E278 · Waldplanet: Playtest-Fix: Atem und Feuerstein im Stehen nutzen](E278.md) | E242 E243 |
| [E279 · Waldplanet: Playtest-Fix: sämtliche Impact-VFX veredeln, Lava Gun neu abstimmen](E279.md) | E243 |
| [E280 · Waldplanet: Playtest-Fix: Werkzeug-Eigensound auch ohne Schneekontakt](E280.md) | E243 |
| [E281 · Waldplanet: Playtest-Fix: zuverlässige lokale Schneefreilegung auf Bäumen](E281.md) | E242 E243 |

### Waldplanet · Fahrzeug-Playtest-Korrektur (Auftraggeber 28.12.2026, 21:24 MEZ)

G-Klasse nur Transport; sichtbare einzigartige Schneeschmelzgeräte mit 3D-Effekten an Unimog, Cessna, Hovercraft. UFO-Strahl geschützt, Sci-Fi-UFO-Sound ergänzen. Neuere Entscheidung ersetzt die frühere pauschale Wärmearbeit aller regulären Fahrzeuge.

| Ticket | Braucht |
| --- | --- |
| [E282 · Waldplanet: G-Klasse ausschließlich als Transportfahrzeug](E282.md) | E247 |
| [E283 · Waldplanet: Sichtbar integrierte Schneeschmelzgeräte an Unimog, Cessna und Hovercraft](E283.md) | E241 |
| [E284 · Waldplanet: Fahrzeug-Schneeschmelze: echte 3D-VFX und sichtbares Kontaktfeedback](E284.md) | E273 E283 |
| [E285 · Waldplanet: UFO: charakteristischer wabernder Sci-Fi-Klang](E285.md) | E274 |
| [E287 · Waldplanet: GTA-artige Luftsteuerung und spaßiges Fahrzeugfahrwerk](E287.md) | E267 |
| [E288 · Waldplanet: Spielerfahrzeuge ohne Energieverbrauch, Energie ausschließlich für autonome Roboter](E288.md) | E267 |

### Waldplanet · Weltgrößen-Auswahl

| Ticket | Braucht |
| --- | --- |
| [E289 · Waldplanet: drei wählbare Planetengrößen (Klein, Mittel, Groß)](E289.md) | E242 E243 E244 E247 E249 E265 |
| [E290 · Waldplanet: unterschiedliche natürliche Cozy-Biome und sanfte Übergänge](E290.md) | E242 E244 E246 E257 E258 E259 E289 |
| [E291 · Waldplanet: Arcadige Cessna-Flugsteuerung wie in GTA](E291.md) | E267 E287 E288 |
| [E292 · Waldplanet: lokaler Zwei-Spieler-Splitscreen-Koop](E292.md) | E249 E265 E267 E268 E289 |
| [E293 · Waldplanet: vollständige Anzeige-/Grafik-/Audio-Einstellungen](E293.md) | E265 E256 |
| [E294 · Waldplanet: frei belegbare Steuerung und explizite Eingabemethoden](E294.md) | E265 E287 E291 E292 |
| [E295 · Waldplanet: optimierter finaler Shipping-Build ohne Windows-Konsole](E295.md) | E271 |


### Separate Marketing-Kampagne · Ziel E321 (Auftraggeber 30.12.2026)

**Nur separater Astra 6.3 Marketing-Chat nach ausdrücklicher Zuteilung.** Nicht Teil des Produktziels E250; keine automatische Übernahme durch Kernteam/Doti/Claude. Bewusst eigener Nummernblock E310–E321, um Überschneidungen mit der laufenden Produktentwicklung zu vermeiden. [Creative Brief und Übergabe](../docs/marketing/README.md). `python tools/tickets.py --ziel E321`.

| Ticket | Braucht |
| --- | --- |
| [E310 · Marketing: Markenstrategie, Key Message und Creative Bible](E310.md) | - |
| [E311 · Marketing: Reproduzierbare Gameplay-Capture und Medienpipeline](E311.md) | E310 |
| [E312 · Marketing Short 01: satisfying thaw – Schnee zu Frühling](E312.md) | E310 E311 |
| [E313 · Marketing Short 02: Incremental – vom ersten Atemzug zur großen Maschine](E313.md) | E310 E311 |
| [E314 · Marketing Short 03: Zwei Spieler, eine gemeinsame Welt](E314.md) | E310 E311 |
| [E315 · Marketing Short 04: Automation – kleine Helfer, große Wirkung](E315.md) | E310 E311 |
| [E316 · Marketing Shorts 05 und 06: Katzen, Dörfer und Waldplanet](E316.md) | E310 E311 |
| [E317 · Marketing: Steam-Gameplay-Trailer und Reveal-Teaser](E317.md) | E310 E311 E312 E313 E314 E315 E316 |
| [E318 · Marketing: Premium Key Art, Logo und Steam-Capsule-Set](E318.md) | E310 |
| [E319 · Marketing: Screenshot-Galerie, Social-Banner und Pressemotive](E319.md) | E310 E311 E318 |
| [E320 · Marketing: Steam-Coming-Soon-Seite, Store Copy und Kampagnenplan](E320.md) | E310 E318 E319 |
| [E321 · Marketing: Kampagnen-Gesamtabnahme und exportfertiges Übergabepaket](E321.md) | E312 E313 E314 E315 E316 E317 E318 E319 E320 |

### Waldplanet · Dorfleben und Wildtiere (Auftraggeber 30.12.2026)

Separates Folgepaket E330–E339, produktive Waldplanet-Integration: [verbindliches Design, Bestandsabgleich und Teamgrenzen](../docs/waldplanet-leben.md). Vorhandene E248/E255/E246-Bausteine weiterverwenden. E250 und Marketing werden nicht automatisch umgeplant. Nur nach ausdrücklicher Zuteilung beginnen; `python tools/tickets.py --ziel E339`.

| Ticket | Braucht |
| --- | --- |
| [E330 · Waldplanet: bestätigtes Auftauen, unsichtbare Rückkehr und gemeinsamer Lebenszyklus](E330.md) | E244 E245 E248 E249 E255 |
| [E331 · Waldplanet: Dorfbewohner – Cozy-Originalmodelle, Rig und Handlungsanimationen](E331.md) | E246 |
| [E332 · Waldplanet: Dorfbewohner am Holzplatz und kleine Gesprächsgruppen](E332.md) | E330 E331 |
| [E333 · Waldplanet: Angler am Seeufer und auf dem Ruderboot](E333.md) | E330 E331 E254 |
| [E334 · Waldplanet: Dorfplatzfeuer und kochende Bewohner in Blockhäusern](E334.md) | E330 E331 E253 |
| [E335 · Waldplanet: entspannte Katzen auf Dächern und liegende Dorfhunde](E335.md) | E330 E246 |
| [E336 · Waldplanet: friedliche singende, sitzende und fliegende Vögel](E336.md) | E330 E255 |
| [E337 · Waldplanet: Cozy-Wildtier-Assets – Fuchs, Hase und Reh](E337.md) | E244 |
| [E338 · Waldplanet: schreckhafte Wildtiere mit sichtbarer Flucht und verdecktem Despawn](E338.md) | E330 E337 |
| [E339 · Waldplanet: integrierter lebendiger Planet – Dorfleben und Wildtiere](E339.md) | E332 E333 E334 E335 E336 E338 |

### Spielstart nach Playtest 30.12.2026

| Ticket | Braucht |
| --- | --- |
| [E340 · Waldplanet: Main Base als bereits aufgetautes Zuhause](E340.md) | E246 |
| [E341 · Waldplanet: hochwertiger Welt-Ladebildschirm und nahtloser Spielstart](E341.md) | E265 |
| [E342 · Waldplanet: Objektfrost zählt als echte Schmelzfläche, Verdienst und Weltfortschritt (dringend)](E342.md) | E243 E245 E248 E281 |
| [E343 · Waldplanet: Microstutter beim Schmelzen beseitigen und Schmelze kontinuierlich animieren (Playtest)](E343.md) | E245 E276 |
| [E353 - Waldplanet: Bevy Chrome Trace - echte Systemkosten und Frame-Pacing](E353.md) | E245 E276 |
| [E344 · Waldplanet: VSync frei wählbar und flexibler FPS-Limiter mit Slider](E344.md) | E293 |


### A Little Warmer – verbindliche Logo-basierte UI-/HUD-Art-Direction (31.12.2026)

Die bestätigte [Branding-Referenz](../art/branding/README.md) und das [Logo V1](../art/branding/a-little-warmer-logo-v1.png) gelten produktweit. E345 liefert zuerst einen gemeinsamen Art-/Komponentenvertrag; E346–E351 anschließend sechs getrennte Stilpakete mit festgelegten Schnittstellen. Bestehende echte Lunex-/Input-/Save-/Gameplay-Owner weiterverwenden. Das Hauptmenü zeigt unsere Hütte mit der vorhandenen Katze, kein abstraktes Standardmenü. E352 ist Pflichtgate für E250; keine personenbezogene Freigabe und keine doppelten GPU-Läufe als Warteblockade. Board-Reservierung vor Beginn, keinen zusätzlichen Worktree auf Jans PC.

| Ticket | Braucht |
| --- | --- |
| [E345 · A Little Warmer: verbindliches UI-Art-Direction- und Lunex-Designsystem](E345.md) | E241 |
| [E346 · A Little Warmer: neue hochwertige ikonische SVG-/Illustrationsbibliothek](E346.md) | E345 |
| [E347 · A Little Warmer: ikonisches Hauptmenü in der Cozy-Hütte mit unserer Katze](E347.md) | E345 E265 |
| [E348 · A Little Warmer: ikonisches Gameplay-HUD, Feldbuch und Rückmeldungen](E348.md) | E345 E265 |
| [E349 · A Little Warmer: hochwertiger Shop, Forschung, Flotte, Roboter und Industrie-UI](E349.md) | E345 E265 E269 |
| [E350 · A Little Warmer: Karte, Einstellungen, Dialoge und vollständige Navigation im gleichen Stil](E350.md) | E345 E265 E293 E294 |
| [E351 · A Little Warmer: hochwertige UI-Animation, Sound-Feedback und Accessibility](E351.md) | E345 E265 |
| [E352 · A Little Warmer: verbindliche produktive UI-/HUD-Gesamtabnahme und Konsistenz-Gate](E352.md) | E346 E347 E348 E349 E350 E351 E341 E265 E293 E294 E344 |

**Abnahme für alle Tickets** · Der Hauptagent entscheidet nach [AGENTS.md](../AGENTS.md#abnahme-vor-dem-merge). Persönliches Playtest-Feedback blockiert weder Abschluss noch Folgeaufträge. Fehlende Pflichtnachweise und Mängel bleiben Blocker.

## Historischer Ticketindex E01–E240 (nur Referenz, keine Zuteilung)

**Alle folgenden Ziele und Arbeitsanweisungen sind archiviert.** Historische Status und Abnahmebelege bleiben unverändert, aber keine alten Aufgaben starten. Alle Übernahmen stehen im neuen aktiven Graphen oben. Für Altbestand ausdrücklich `python tools/tickets.py --historisch` benutzen.

## Gemeinsame historische Endabnahme · E238

| Ticket | Braucht |
| --- | --- |
| [E238 · Gemeinsame Endabnahme der nachweislich feature-complete Tickets](E238.md) | dynamisch: ausschließlich explizit delegierte Restnachweise |

`abnahmebereit` bedeutet nachweislich feature-complete auf Main, nicht endgültig abgenommen. Nur die konkrete gemeinsame Abschlussprüfung wird nach E238 verlagert; fehlende Features, Assets, lokale Pflichtnachweise und bekannte Mängel bleiben `offen`. Im Originalticket werden `Featurebeleg`, `Restnachweis` und `Sammelabnahme E238` festgehalten. Folgeaufträge dürfen auf vollständige Implementationen aufbauen; E238 bleibt bis zum echten gemeinsamen Nachweis offen. Die ursprünglichen Kriterien werden nicht gelöscht.

## E228–E234 · Unabhängiger Architektur- und Bug-Audit

Sieben gebündelte Folgeaufträge aus dem rein lesenden Sechs-Agenten-Audit auf 519e355 vom 27.12.2026. **Nur nach ausdrücklicher Zuteilung beginnen; keine Änderung bestehender Teamziele und keine Doppelarbeit an laufenden Tickets.** Originalbefunde, konkrete Regressionen und Bezug auf die künftigen Tickets stehen in den Einzelaufträgen. Vor Beginn aktuelle Codepfade prüfen; bereits behobene Punkte nachweisen. E228 zuerst für den Kampagnenausbau priorisieren; E229/E230 vor der breiten Welt-/Flottenskalierung, E232 vor E194, E233/E234 vor bzw. gemeinsam mit E191 und dem nächsten Release. Die genannten späteren Tickets sind Koordinationshinweise, keine automatisch geänderten Abhängigkeiten.

| Ticket | Braucht |
| --- | --- |
| [E228 · Koop unter Last: Save, Rejoin, Posen und Kaufquittungen](E228.md) | E112 |
| [E229 · Eis- und Wassergeometrie: Nachbarinvalidierung und Renderbudget](E229.md) | E99 E108 |
| [E230 · Skalierung: Flora, geparkte Roboter und Statistik ohne Dauerarbeit](E230.md) | E104 E109 |
| [E231 · Gameplay-Randfälle: freie Stellplätze, Versorgung und sichtbare Rückmeldung](E231.md) | E109 |
| [E232 · Balancing-Simulator und konsistente Preis-/Profilprüfung](E232.md) | E193 |
| [E233 · Studio- und UI-Integration: Audio, Reconnect, Visor und Overlay](E233.md) | E190 |
| [E234 · Release- und Test-Sicherheit: Lizenzbeilagen und isolierte Testwelten](E234.md) | E190 |

## Visuelles Zielbild und durchgehende Eiswelt

Neue Aufträge erst nach ausdrücklicher Zuteilung beginnen; laufende Teamziele und Worktrees bleiben unverändert. E226 enthält die vom Auftraggeber festgelegte Art-Direction-Referenz für neue visuelle Arbeiten. E227 ergänzt die vorhandenen Eis-, Natur- und Fundsysteme gezielt.

| Ticket | Braucht |
| --- | --- |
| [E226 · Art Direction: charmante, lebendige Eisplanet-Welt](E226.md) | - |
| [E227 · Geschlossene Eiskugel, rundes 3D-Schmelzen und lebendige Welt unter dem Eis](E227.md) | E104 |
| [E235 · Abgenommene Himmelgestaltung im Spiel integrieren](E235.md) | E169 |
| [E236 · Geländewagen, Feuerstock, Feuerzeug und gemeinsame Modellstufen](E236.md) | - |
| [E237 · Menüstruktur nach dem bewährten Minecraft-Prinzip (Doti)](E237.md) | E33 E191 E158 |
| [E239 · Nahtlose LOD- und Impostor-Übergänge ohne Blopping](E239.md) | E40 E116 E117 E226 E227 E236 |
| [E240 · Claude: finaler Cozy-Artpass für Roboter, Spieler, Automation und Gebäude](E240.md) | - |

## Klanggestaltung

| Ticket | Braucht |
| --- | --- |
| [E225 · Werkzeuge und Fahrzeuge mit Fourier-Synthese hörbar unterscheiden](E225.md) | E50 E68 |

<a id="expedition"></a>
## E192–E224 · Expedition, Logistik und Wettbewerbe

Die bestehenden Ziele der [beiden Teams](../docs/teamarbeit.md) bleiben unverändert. Neue Tickets nur nach ausdrücklicher Zuteilung übernehmen. Der Hauptagent koordiniert zentrale Änderungen. Der Dateipfad nennt den eigenen Arbeitsbereich.

- **Frühstart** mit `python tools/tickets.py --ziel E193`. E192 und E193 sind unabhängig vom Spielausbau. Der Simulator liest die vorhandenen Werte und arbeitet in tools/simulation/. E194 ergänzt echte Volumendaten nach E111.
- **Erste gemeinsame Expedition** mit `python tools/tickets.py --ziel E223`. Fundstücke, Reaktionen, Koop-Fahrzeuge und Satellitenansicht zusammen prüfen. Bereits laufende Voraussetzungen beim zuständigen Team belassen.
- **Gesamtabnahme** mit `python tools/tickets.py --ziel E224`. Die übrigen Stränge für Logistik, Technik, Atmosphäre und Challenges können nach ihren eigenen Voraussetzungen parallel starten.

### Gemeinsame Vorgaben

- Einstellbare Spielwerte in assets/balancing.toml pflegen. Die Rechenhilfe darf abgeleitete Werte ausweisen. Simulationsergebnisse sind Schätzungen und müssen als solche erkennbar sein.
- Bestehende Hostlogik für Schichtabtrag, Geld und Feldabschluss nutzen. Natürliche Quellen und Maschinen als eigene Ursachen buchen. Bei 98 % schließt nur das betroffene Feld. Alle neuen Systeme solo, mit Gast und nach Wiedereinstieg prüfen.
- Karte, Statistik, Menü und Steuerung erweitern. Deutsch, Englisch, Maus, Tastatur, Controller und reduzierte Bewegung berücksichtigen. Neue Modelle nach [Modellqualität](../docs/modellqualitaet.md) prüfen.
- Testprofile, Replays und Freeplay bleiben von offiziellen Wertungen getrennt. Nur ausdrücklich freigegebene Ergebnisse teilen. Keine externen Dienste für den normalen Spielstart voraussetzen.

| Ticket | Braucht |
| --- | --- |
| [E192 · Balance-Simulator für die ersten Spielstunden](E192.md) | - |
| [E193 · Tausende Spielverläufe und Engpässe vergleichen](E193.md) | E192 |
| [E194 · Volumenwirtschaft mit Playtests kalibrieren](E194.md) | E193 E111 |
| [E195 · Replays zur Fehlersuche](E195.md) | E112 |
| [E196 · Automatisierter Koop-Dauertest](E196.md) | E195 |
| [E197 · Live-Balancing für Entwicklungsrunden](E197.md) | E115 E157 |
| [E198 · Playtest-Feedback direkt am Fundort](E198.md) | E191 |
| [E199 · Eingefrorene Fundstücke und Entdeckung](E199.md) | E104 E106 |
| [E200 · Fundstücke modellieren und bergen](E200.md) | E199 |
| [E201 · Gemeinsames Museum in der Homebase](E201.md) | E200 E130 |
| [E202 · Kettenreaktionen mit begrenzter Rechenlast](E202.md) | E112 |
| [E203 · Gletscherbruch und abfließendes Schmelzwasser](E203.md) | E202 E108 |
| [E204 · Gasfelder für gezielte Schmelzimpulse nutzen](E204.md) | E202 E109 |
| [E205 · Beifahrersitze und gemeinsame Fahrt](E205.md) | E134 |
| [E206 · Bedienbarer Plasma-Geschützturm](E206.md) | E205 E133 |
| [E207 · Strahlen zu zweit kombinieren](E207.md) | E100 E103 |
| [E208 · High Five, Emotes und Aufgabenmarker](E208.md) | E112 |
| [E209 · Gemeinsame Großbauprojekte](E209.md) | E208 E131 |
| [E210 · Stufenlos von der Egoansicht in den Orbit](E210.md) | E106 E116 |
| [E211 · Robotergruppen und Arbeitsgebiete steuern](E211.md) | E210 E208 E109 |
| [E212 · Ressourcenkarten, Engpässe und Leitungsplanung](E212.md) | E210 E124 E140 |
| [E213 · Unterirdische Pipelines und mobile Raffinerie](E213.md) | E212 E136 |
| [E214 · Automatische Tankwagen und Transportdrohnen](E214.md) | E211 E213 E139 |
| [E215 · Schnellreisestationen und Magnetbahn](E215.md) | E210 E130 |
| [E216 · Modularer industrieller Schmelzzug](E216.md) | E215 E209 E214 E138 |
| [E217 · Fahrzeugdetails bei Schnee und Nacht](E217.md) | E134 E154 E127 |
| [E218 · Spiegelndes Eis, Handschuhe und Startsequenzen](E218.md) | E155 E119 |
| [E219 · Feuerwerk und Erkundung nach dem Sieg](E219.md) | E142 E201 |
| [E220 · Gemeinsamer Tagesseed und Wochenplanet](E220.md) | E143 E161 |
| [E221 · Speedrun, Atem-, Fahrzeug- und Energiesparwettbewerb](E221.md) | E220 E160 |
| [E222 · Freundesranglisten für Challenges](E222.md) | E221 E122 E163 |
| [E223 · Koop-Probe von der Fundstelle zur Orbitalsteuerung](E223.md) | E203 E204 E206 E207 E211 E212 E201 |
| [E224 · Gesamtabnahme von Logistik und Wettbewerben](E224.md) | E194 E196 E197 E198 E216 E217 E218 E219 E222 E223 |

## Parallel nach E155 · Grafikteam und Kernteam

[Zuständigkeiten, Dateigrenzen und beide Startprompts](../docs/teamarbeit.md). Dot arbeitet unmittelbar nach E155 mit `python tools/tickets.py --ziel E190` weiter. Die ersten sechs Plätze gehen an E167–E172. E191 gehört ausschließlich dem Kernteam. Dessen bisherige Ziele bleiben unabhängig erreichbar.

| Ticket | Braucht |
| --- | --- |
| [E167 · Blender-Export für Bevy automatisieren](E167.md) | E155 |
| [E168 · Naturbibliothek für Wald und Felsküste](E168.md) | E155 |
| [E169 · Himmel, Polarlicht und Tagesfarben](E169.md) | E155 |
| [E170 · Deutsch-englischer Textkatalog und Layoutprüfung](E170.md) | E155 |
| [E171 · Windows-Builds für gemeinsame Playtests](E171.md) | E155 |
| [E172 · Performance-Anzeige und Vergleichsszenen](E172.md) | E155 |
| [E173 · UVs, Materialien und Modellanschlüsse prüfen](E173.md) | E167 |
| [E174 · LOD-Varianten ohne zerstörte Silhouetten](E174.md) | E167 |
| [E175 · Drehbare Modell- und Materialvorschau](E175.md) | E168 |
| [E176 · Nebel, Sturm und Gewitter als Darstellung](E176.md) | E169 |
| [E177 · Atemwolken, Visierfrost und Kamerareaktionen](E177.md) | E172 |
| [E178 · Fußabdrücke und Reifenspuren auf Schnee](E178.md) | E168 |
| [E179 · Funken und glühende Metallteile unter Last](E179.md) | E172 |
| [E180 · Räumliche Natur- und Wettergeräusche](E180.md) | E169 |
| [E181 · Tastenbelegung und Controller-Hinweise](E181.md) | E170 |
| [E182 · Grafikprofile und barrierearme Darstellung](E182.md) | E170 E172 |
| [E183 · Fotomodus für den freigelegten Planeten](E183.md) | E175 E182 |
| [E184 · Interaktiver Einstieg und illustrierte Ladebilder](E184.md) | E170 |
| [E185 · Abzeichen für die spätere Erfolgsgalerie](E185.md) | E170 |
| [E186 · Sicherer lokaler Playtest-Updater](E186.md) | E171 |
| [E187 · Fehlerbericht mit freiwilligem Screenshot](E187.md) | E171 E172 |
| [E188 · Modellpipeline vom Export bis zur Sichtprüfung](E188.md) | E173 E174 E175 |
| [E189 · Bevy-Probe und ein gemeinsamer Einstieg für die Grafik](E189.md) | E176 E177 E178 E179 E180 E181 E182 E183 E184 E185 E187 |
| [E190 · Übergabe des Grafikteams und Playtest-Paket](E190.md) | E188 E189 E186 |
| [E191 · Kernteam integriert und prüft das Grafikpaket](E191.md) | E190 |

<a id="freeplay"></a>
## E145–E166 · Grafik vorziehen, freie Spielregeln nach E144

**Grafikteam ab sofort** mit `python tools/tickets.py --ziel E155`. Nur E145–E155 bearbeiten. E145 und E150 zuerst. Nach E145 sind E146, E147 und E149 unabhängig, nach E150 ebenso E151, E152 und E153. E148 und E154 folgen ihren Eingaben. E155 prüft die integrierte Szene. Noch fehlende Kampagneninhalte übernimmt E165.

**Spielmodi nach E144** mit `python tools/tickets.py --ziel E166`. E156–E162 umfassen Moduswahl, Regeln, Presets und Koop. E163–E164 liefern Erfolge, E165–E166 verbinden beide Arbeitsbereiche.

- Der Hauptagent koordiniert gemeinsam genutzte Dateien einschließlich Cargo, Lunex, Modellregistrierung, Save, Netzwerk und Balancing. Quellgrafiken, reproduzierbare Exporte, Lizenzbelege und die [Modellqualität](../docs/modellqualitaet.md) gehören zur Abnahme. Bestehende Arbeit anderer Teams erhalten.
- Die zentrale TOML liefert alle Standardwerte. Freeplay und Sandbox speichern daraus abgeleitete Profile im jeweiligen Spielstand. Die Datei selbst bleibt unverändert. Modifizierte Spielstände bleiben dauerhaft von Erfolgen ausgeschlossen.

| Ticket | Braucht |
| --- | --- |
| [E145 · SVG-Stil und Darstellung in Lunex](E145.md) | - |
| [E146 · Werkzeug- und Fahrzeugillustrationen](E146.md) | E145 |
| [E147 · Navigation, Eis, Wetter und Ressourcen](E147.md) | E145 |
| [E148 · Animierte Icons und Fokus in Lunex](E148.md) | E146 E147 |
| [E149 · Heizroboter als eigenes Maskottchen](E149.md) | E145 |
| [E150 · PBR-Trim-Sheets und UV-Regeln](E150.md) | - |
| [E151 · Space-Tech-Sheet für Werkzeuge und Maschinen](E151.md) | E150 |
| [E152 · Fahrzeug-Sheet für Karosserie und Cockpit](E152.md) | E150 |
| [E153 · Homebase-Sheet und industrielle Markierungen](E153.md) | E150 |
| [E154 · Frost, Ruß, Hitze und Gebrauchsspuren](E154.md) | E151 E152 E153 |
| [E155 · Frühe Sichtabnahme für Icons und Materialien](E155.md) | E148 E149 E154 |
| [E156 · Kampagne, Freeplay und Sandbox sauber trennen](E156.md) | E144 |
| [E157 · Balancingwerte als editierbares Weltprofil](E157.md) | E156 |
| [E158 · Freeplay-Editor und Planetenvorschau](E158.md) | E157 |
| [E159 · Wirtschaft, Werkzeuge, Umwelt und Komfortregeln](E159.md) | E158 |
| [E160 · Acht Freeplay-Vorlagen und Dateiaustausch](E160.md) | E159 |
| [E161 · Hostprofil und Erfolgssperre im Koop](E161.md) | E157 |
| [E162 · Sandbox mit eigenen Bau- und Testwerkzeugen](E162.md) | E159 E161 |
| [E163 · Erfolge aus bestätigten Kampagnenereignissen](E163.md) | E156 E161 |
| [E164 · Illustrierte SVG-Abzeichen und Erfolgsgalerie](E164.md) | E163 E145 |
| [E165 · Grafik auf Endgame, Forschung und neue Modi übertragen](E165.md) | E155 E160 E162 E164 |
| [E166 · Gesamtabnahme für Grafik und freie Spielregeln](E166.md) | E165 |

<a id="kampagne"></a>
## Nach E112 · Von der Forschungsstation zum zweiten Planeten

Die Kampagne beginnt nach [E112](E112.md). Für die erste gemeinsame Spielprobe mit `python tools/tickets.py --ziel E137` arbeiten. Bei vier Plätzen zuerst E113 Spielwerte, E114 Spielstände, E120 Sprachen und E118 Audio verteilen. Danach freie Plätze nach Abhängigkeiten besetzen. Für den gesamten Ausbau `python tools/tickets.py --ziel E144` nutzen. Steam früh parallel prüfen, da die externe Abnahme eigene Zugänge benötigt.

- **E137** prüft die erste Runde mit Forschung, wachsender Basis, Wetter, Fahrzeugumbauten, Controller und Produktionsdaten.
- **E141** führt Schwerindustrie, Drohnen und Orbit zu mehreren gleichzeitig sichtbaren Schmelzfronten zusammen.
- **E144** prüft zusätzlich Zeitraffer, Prestige, Folgeplaneten und Steam. Bei fehlender Steam-Abnahme bleiben die übrigen Wege bis E143 unabhängig spielbar.

### Gemeinsame Vorgaben

- Die Dateiangabe nennt den eigenen Arbeitsbereich. Bestehende Systeme erweitern. Der Hauptagent koordiniert zentrale Änderungen an Cargo, Modulregistrierung, TOML, Rechenhilfe, Hostprotokoll, Save, Eingabe und Lunex. Gameplaywerte bleiben ohne Build in assets/balancing.toml veränderbar.
- Der Host bestätigt Teamkäufe und Abtrag genau einmal. Für jede Erweiterung Speichern, Laden und Gast-Rejoin mitliefern. Alte Welten, bisherige Einladungswege und Handwerkzeuge ohne Ladepflicht erhalten.
- Neue Oberflächen in Deutsch und Englisch mit Maus, Tastatur und Controller bedienen. Ab E120 und E121 auch früher entstandene Ansichten nachziehen. Für Modelle die [Konstruktionsregeln](../docs/modellqualitaet.md) und für Motoren Firing Order anwenden.
- Vergleichbare Szenen aufnehmen. Bei Leistungsänderungen Seed, Hardware, Kamera, Bildzeiten und Speicher festhalten. Spielzeit, Einnahmen und Abtrag je Stufe vergleichen. Unterschiedliche Entscheidungen sollen wirtschaftlich sinnvoll bleiben.

| Ticket | Braucht |
| --- | --- |
| [E113 · Spielwerte nach Systemen gliedern](E113.md) | E112 |
| [E114 · Spielstände und Kampagnen sicher migrieren](E114.md) | E112 |
| [E115 · Entwicklerkonsole und reproduzierbare Testwelten](E115.md) | E112 |
| [E116 · Gelände und Vegetation kachelweise streamen](E116.md) | E112 |
| [E117 · GPU-Instancing für dichte Landschaften](E117.md) | E116 |
| [E118 · Entfernte Motoren und Maschinen akustisch virtualisieren](E118.md) | E112 |
| [E119 · Partikel und Projektile unter Dauerlast wiederverwenden](E119.md) | E112 |
| [E120 · Deutsch und Englisch in allen Spielansichten](E120.md) | E112 |
| [E121 · Controller vom Hauptmenü bis ins Cockpit](E121.md) | E120 |
| [E122 · Steam-Einladung für die Koop-Runde](E122.md) | E112 |
| [E123 · Produktionsdaten und persönliche Rekorde](E123.md) | E114 |
| [E124 · Produktionsdiagramme und Zeit bis zum Sieg](E124.md) | E123 E120 |
| [E125 · Planeten-Zeitraffer vom Atem bis zum letzten Feld](E125.md) | E123 |
| [E126 · Tag, Nacht und Polarlichter](E126.md) | E113 |
| [E127 · Schneesturm, Nebel, Eisregen und Gewitter](E127.md) | E126 E118 |
| [E128 · Gemeinsamer Forschungsbaum mit fünf Wegen](E128.md) | E113 E114 E120 |
| [E129 · Homebase wächst zur Werkstatt und Garage](E129.md) | E128 |
| [E130 · Hangar, Lager und Roboterstation](E130.md) | E129 |
| [E131 · Industriekomplex und orbitaler Raumhafen](E131.md) | E130 |
| [E132 · Motoren, Turbolader und größere Tanks](E132.md) | E129 |
| [E133 · Anbaugeräte und Lackierungen](E133.md) | E129 |
| [E134 · Fahrbare Cockpits mit funktionierenden Instrumenten](E134.md) | E132 E121 |
| [E135 · Abschleppseil und Fahrzeugbergung im Koop](E135.md) | E129 |
| [E136 · Gasanhänger für mobile Versorgung](E136.md) | E135 E133 |
| [E137 · Erste Abnahme von Forschung bis Industrie](E137.md) | E124 E127 E130 E134 E136 E115 |
| [E138 · Schmelzpanzer und mobiler Fusionsreaktor](E138.md) | E137 E131 |
| [E139 · Autonome Drohnenschwärme](E139.md) | E137 E117 E119 |
| [E140 · Orbitale Laser und globale Zielplanung](E140.md) | E138 |
| [E141 · Mini-Sonnen und regionale Schmelzfronten](E141.md) | E140 E139 |
| [E142 · Sieg, Planetenarchiv und Prestige](E142.md) | E141 E125 |
| [E143 · Neue Planeten mit eigener Gravitation und Geologie](E143.md) | E142 |
| [E144 · Gesamtabnahme vom Atem bis zum zweiten Planeten](E144.md) | E143 E122 |

## Nächster Ausbau E91–E112 · Unter dem Eis

[Recherche, Lizenzgrenzen und Architektur](../docs/eisplanet-ausbau.md). E69–E90 läuft unabhängig weiter. Neue Arbeiten auf den jeweils integrierten Stand setzen. Bei Überschneidungen mit E69–E90 die Zuständigkeit für gemeinsame Dateien vorab klären. Der Hauptagent integriert Cargo, Balancing, Shaderanschlüsse, Save, Netzwerk, Shop und Modulregistrierung. Die Dateiangabe nennt den eigenen Arbeitsbereich.

**Erste Spielprobe** mit `python tools/tickets.py --ziel E105`. Parallel starten E91 Generatorvergleich, E92 freie Assets, E93 Materialwerte und E94 Tiefenspeicher. E106 gehört schon zur ersten Probe. Danach mit `python tools/tickets.py --ziel E112` Biome, Wasser, Flotte, Sound und Balance vervollständigen. Die Gesamtabnahme erfolgt mit dem integrierten E90-Weltprofil.

| Ticket | Braucht |
| --- | --- |
| [E91 · Planeten-Engine mit Lunex und Hexraster erproben](E91.md) | - |
| [E92 · Freie Natur und Eis als gemeinsames Materialset](E92.md) | - |
| [E93 · Weltprofil und acht Eissorten abstimmbar machen](E93.md) | - |
| [E94 · Sparsamer Tiefenspeicher für Atem bis Flotte](E94.md) | - |
| [E95 · Relief aus Seed und gemeinsame Höhenabfrage](E95.md) | E91 E93 |
| [E96 · Schichten, Adern und erreichbare Startgebiete](E96.md) | E95 |
| [E97 · Volumenabtrag und Feldabschluss](E97.md) | E94 E96 |
| [E98 · Begehbare Krater und echte Strahltreffer](E98.md) | E97 |
| [E99 · Schimmernde Eiswände und Schmelzrand](E99.md) | E97 E92 |
| [E100 · Werkzeugprofile für Tiefe und Spezialisierung](E100.md) | E97 |
| [E101 · Teamkonto nach Eisvolumen und Material](E101.md) | E97 |
| [E102 · Versionierte Saves für veränderte Eissäulen](E102.md) | E97 E101 |
| [E103 · Host-Deltas und Rejoin im selben Graben](E103.md) | E102 E98 |
| [E104 · Erste freigelegte Waldlichtung](E104.md) | E99 E98 |
| [E105 · Spielprobe vom ersten Atemzug zur Waldlichtung](E105.md) | E103 E104 E100 E106 |
| [E106 · Scanner, Werkzeughilfe und Erlösanzeige](E106.md) | E100 E101 |
| [E107 · Sechs Biome mit erkennbaren Übergängen](E107.md) | E105 |
| [E108 · Küsten, Schmelzwasser und Atmosphäre](E108.md) | E107 |
| [E109 · Fahrzeuge, Helfer und Versorgung auf veränderlichem Boden](E109.md) | E105 |
| [E110 · Eisbruch, Resonanz und erwachende Natur](E110.md) | E105 |
| [E111 · Wirtschaft und Spieltempo über mehrere Seeds](E111.md) | E109 E107 |
| [E112 · Gesamtabnahme des lebendigen Eisplaneten](E112.md) | E108 E110 E111 |

## Qualitätsrunde E69–E90

**[E88](E88.md) zuerst spielen und beurteilen.** Danach bis [E89](E89.md) ausbauen. Parallel starten E69 Licht, E75 Lunex, E80 Homebase, E83 Jetpack, E85 Antrieb und E90 Weltgröße. Bei vier Plätzen E83 nach dem ersten freien Platz einplanen. Frühe Muster kritisch prüfen, bevor derselbe Stil auf alle Varianten übertragen wird.

> Arbeite nach AGENTS.md bis E88. Nutze python tools/tickets.py --ziel E88 und eigene Worktrees. Teile unabhängige Tickets auf. Prüfe Belege im Spiel, korrigiere Schwächen und halte Tickets mit fehlenden Pflichtnachweisen offen.

Für die Gesamtrunde E89 einsetzen. E32–E68 sind [technisch integriert](../docs/ausbau-abnahme.md), teils mit offenen Nachweisen. Bestehende Arbeit prüfen und gezielt nachbessern. Der Hauptagent koordiniert gemeinsame Dateien einschließlich Balancing, Save, Netzwerk, Mixer und Modulregistrierung. Neue Dateipfade sind Arbeitsvorschläge.

| Ticket | Braucht |
| --- | --- |
| [E69 · Licht und Material am ersten Ausgang](E69.md) | - |
| [E70 · Eis mit Tiefe und echter Schmelzkante](E70.md) | E69 |
| [E71 · Gelände und Orientierung aus der Luft](E71.md) | E70 |
| [E72 · Hände und alle 14 Werkzeuge neu ausarbeiten](E72.md) | E69 |
| [E73 · Fahrzeugdesign und Cockpits für fünf Fahrzeuge](E73.md) | E69 |
| [E74 · Roboter und Versorgung als zusammenhängende Maschinen](E74.md) | E69 |
| [E75 · Lunex und Bevypunk als Maßstab für die Bedienung](E75.md) | - |
| [E76 · Hauptmenü in der Station und Koop in wenigen Schritten](E76.md) | E75 E81 |
| [E77 · Werkbank, Shop und Einstellungen ohne Textwüste](E77.md) | E75 |
| [E78 · HUD für Schmelzen, Flug und Fahrt](E78.md) | E75 E83 E85 |
| [E79 · Menüklang und fühlbare Eingaben](E79.md) | E75 |
| [E80 · Homebase als gemeinsamer Startpunkt](E80.md) | - |
| [E81 · Begehbarer Hangar mit Blick aufs erste Eis](E81.md) | E69 E80 |
| [E82 · Erste Minute und Heimweg](E82.md) | E81 E77 |
| [E83 · Jetpack mit kontrollierbarem Schub im Koop](E83.md) | - |
| [E84 · Jetpack mit Gewicht, Düsen und Landung](E84.md) | E83 E69 |
| [E85 · Fahrtempo und echte Automatik für G-Klasse und Unimog](E85.md) | - |
| [E86 · Firing Order mit hörbarem Gangwechsel](E86.md) | E85 |
| [E87 · Tempo spürbar machen und den Spielmix aufräumen](E87.md) | E86 E84 E79 |
| [E88 · Qualitätsprobe vor dem breiten Ausbau](E88.md) | E70 E76 E78 E79 E84 E86 |
| [E90 · Vierfache Planetenfläche und halbierte Hexagon-Zielfläche](E90.md) | – |
| [E89 · Gemeinsame Abnahme der Qualitätsrunde](E89.md) | E88 E71 E72 E73 E74 E82 E87 E62 E90 |

## Vorige Runde E32–E68

| Ticket | Braucht |
| --- | --- |
| [E32 · Feuerstein und Stahl statt Feuerstock](E32.md) | E15 |
| [E33 · Lunex unter Bevy 0.20 und bedienbare Komponenten](E33.md) | E12 |
| [E34 · Hauptmenü, Fortsetzen und Koop ohne Umwege](E34.md) | E33 E31 |
| [E35 · Shop mit greifbarem Leistungsgewinn](E35.md) | E33 E32 |
| [E36 · HUD, Interaktionen und Karte](E36.md) | E33 |
| [E37 · Pause, Einstellungen und sicheres Verlassen](E37.md) | E33 E48 |
| [E38 · Springen auf der Kugel im Koop](E38.md) | E29 |
| [E39 · Präzises Laufen, Sprinten und Landen](E39.md) | E38 |
| [E40 · Modellstil und Import in Bevy](E40.md) | E29 |
| [E41 · Spielerfigur und Hände in der Egoperspektive](E41.md) | E40 |
| [E42 · Vom Atem bis zum Doppelbrenner](E42.md) | E40 E32 |
| [E43 · Flammenwerfer, Lava und Plasma](E43.md) | E40 |
| [E44 · Geländewagen und Propellerflugzeug](E44.md) | E40 |
| [E45 · Unimog, Hovercraft und Plasma-Raumschiff](E45.md) | E40 |
| [E46 · Roboter und sichtbare Fahrzeughelfer](E46.md) | E40 |
| [E47 · Gasfelder, Leitungen, Solarzellen und Speicher](E47.md) | E40 |
| [E48 · Audiomixer und gemeinsame Klangereignisse](E48.md) | E29 |
| [E49 · Lunex-Menüs hörbar bedienen](E49.md) | E48 E33 |
| [E50 · Vom Atem bis zum Plasmawerfer hörbar eskalieren](E50.md) | E48 E32 |
| [E51 · Schritte, Sprünge und Versorgung vertonen](E51.md) | E48 E39 |
| [E52 · Eis bricht auf und dampft an der Schmelzkante](E52.md) | E29 |
| [E53 · Werkzeuge mit Funken, Flammen und Plasma inszenieren](E53.md) | E29 E32 |
| [E54 · Maschinen und Versorgungsnetze in Bewegung zeigen](E54.md) | E29 |
| [E55 · Hexabschluss, steigenden Bonus und Sieg feiern](E55.md) | E48 E52 |
| [E56 · Planet, Licht und freigelegter Boden](E56.md) | E40 E52 |
| [E57 · Koop-Pings für Restflächen und Tankstellen](E57.md) | E36 |
| [E58 · Die erste Minute ohne Tutorialfenster](E58.md) | E35 E36 E49 E50 E52 |
| [E59 · Animationen und Werkzeuggefühl](E59.md) | E39 E41 E42 E43 E53 |
| [E60 · Letztes Feld und gemeinsamer Rückblick](E60.md) | E36 E55 |
| [E61 · Erste spielbare Ausbaurunde](E61.md) | E34 E37 E58 E59 |
| [E62 · Ausbau gemeinsam abnehmen](E62.md) | E61 E44 E45 E46 E47 E51 E54 E56 E57 E60 E30 E68 |
| [E63 · Firing Order als Klangquelle integrieren](E63.md) | E29 |
| [E64 · G-Klasse und Unimog mit eigenem Motorcharakter](E64.md) | E63 |
| [E65 · Cessna und Hovercraft mit Propellerlast](E65.md) | E63 |
| [E66 · Plasmaschiff mit hörbarem Moduswechsel](E66.md) | E63 |
| [E67 · Drehzahl, Last und räumliche Motorwiedergabe](E67.md) | E48 E63 |
| [E68 · Motoren im Fahrbetrieb abmischen und gegenhören](E68.md) | E64 E65 E66 E67 E51 |

## Archiv · Blockout E01–E31

| Bereich | Aufträge |
| --- | --- |
| Grundlagen | [E01 Schnittstellen](E01.md) · [E02 Raster](E02.md) · [E03 Spielwerte](E03.md) · [E04 Transport](E04.md) |
| Erste Spielminute | [E05 Bewegung](E05.md) · [E06 Eis](E06.md) · [E07 Geld](E07.md) · [E08 Atem](E08.md) |
| Sichtbares Feedback | [E09 Schmelzspuren](E09.md) · [E10 HUD](E10.md) |
| Online-Koop | [E11 Synchronisierung](E11.md) · [E12 Menü und Cloudflare](E12.md) · [E13 Gemeinsame Runde](E13.md) |
| Werkzeugwechsel | [E14 Shop](E14.md) · [E15 Feuerstock bis Lava-Gun](E15.md) · [E16 Lava- und Plasmaprojektile](E16.md) |
| Orientierung und Ziel | [E17 Planetenkarte](E17.md) · [E18 Restflächen und Sieg](E18.md) |
| Flotte | [E20 Steuerung und Upgrades](E20.md) · [E21 G-Klasse und Cessna](E21.md) |
| Bauen und Gas | [E19 Platzierung](E19.md) · [E22 Gasfelder und Pipelines](E22.md) · [E23 Unimog und Hovercraft](E23.md) |
| Strom | [E24 Solarzellen und Akku](E24.md) · [E25 Plasma-Raumschiff](E25.md) |
| Automatisierung | [E26 Roboter und Routen](E26.md) · [E27 Fahrzeughelfer](E27.md) |
| Zusammenspiel | [E28 Erweiterter Koop](E28.md) · [E29 Durchspielbare Runde](E29.md) |
| Danach | [E30 Stabilisierung](E30.md) · [E31 Optionaler Spielstand](E31.md) |

## Aufträge verteilen

Der Hauptagent führt diese Befehle im aktualisierten Hauptverzeichnis auf `main` aus. Die [Auftragsliste](../tools/tickets.py) braucht nur Python und Git. Sie liest Tickets und lokale Worktrees und nimmt selbst keine Änderungen vor.

| Befehl | Ergebnis |
| --- | --- |
| `python tools/tickets.py` | Welche Waldplanet-Tickets sind bereit oder lokal in Arbeit? |
| `python tools/tickets.py --ziel E13` | Historischer Zielgraph, nur als Referenz |
| `python tools/tickets.py --ziel E29` | Historischer Zielgraph, keine Zuteilung |
| `python tools/tickets.py --alle` | Was ist im aktiven E250-Ziel fertig oder fehlt noch? |
| `python tools/tickets.py --historisch` | Gesamter archivierter Altbestand ohne Freigabe zur Arbeit |
| `python tools/tickets.py E06` | Historischen Einzelauftrag als Referenz lesen |

1. Ein Hauptagent teilt die Arbeit zu. Wähle nur bereite Tickets innerhalb des vereinbarten Ziels. Ein Auftrag pro Agent. Die Kennung bestimmt den Branch, etwa `feature/e06`.
2. Der Hauptagent legt für jedes Ticket ein eigenes Arbeitsverzeichnis an, auch für seinen eigenen Beitrag. Beispiel nach dem Fetch mit aktuellem `origin/main` — `git worktree add --no-track -b feature/e06 ../eisplanet-e06 origin/main`. Existiert der Branch bereits, zuerst den bisherigen Arbeitsstand prüfen und fortsetzen.
3. Übergib jedem Agenten Ticket, absoluten Worktree-Pfad und die eigenen Dateien. Nur dort schreiben. Gemeinsame Dateien wie `Cargo.toml`, `Cargo.lock`, `src/main.rs`, Modulregistrierungen und gemeinsame Typen koordiniert der Hauptagent. Fehlende Abhängigkeiten sofort an ihn melden. Die zentrale Wertedatei gehört zunächst E03.
4. Bei Übergabe benennt der Agent die geänderten Dateien, die Schnittstelle, offene Punkte und den Prüfstand. Der Hauptagent verbindet die Module im jeweiligen Feature-Branch und setzt dort im Ticket `**Status** erledigt`, sobald die Kriterien erfüllt sind. Dann gezielt committen, in `main` integrieren und pushen gemäß [AGENTS.md](../AGENTS.md).
5. Den sauberen Ticket-Worktree nach erfolgreicher Integration freigeben. Die Liste erneut ausführen und sofort den nächsten unabhängigen Auftrag vergeben. Wartet ein Agent auf Details eines anderen Moduls, mit kleinen Beispieldaten gegen dessen vereinbarte Schnittstelle arbeiten.

**Status** · `offen` wird automatisch zu „bereit“, wenn alle unter „Braucht“ genannten Tickets auf `main` `erledigt` oder nachweislich `abnahmebereit` sind. Ein lokaler Worktree auf `feature/e06` zeigt E06 als „in Arbeit“. Für weitere Rechner teilen sich die Entwickler die Zuteilung über den Hauptagenten, da fremde Worktrees lokal unsichtbar sind. `abnahmebereit` gibt die nachgewiesene Implementation für Folgearbeit frei, zählt aber nicht als `erledigt` (siehe E238). `pausiert` und `optional` bleiben außerhalb der Auswahl, bis der Hauptagent sie auf `offen` stellt.

## Gemeinsame Schnittstellen

Diese Begriffe sind Arbeitsvereinbarungen für E01 und die folgenden Tickets. Die konkrete Rust-Definition liegt nach E01 im Code. Kein Agent legt eigene Kopien der gemeinsamen Typen an.

| Übergabe | Inhalt und Verantwortung |
| --- | --- |
| `PlayerId`, `HexId` | Stabile Kennungen für Spieler und Felder. E02 liefert die Feldnummern. Positionen gelten relativ zum Planeten und unabhängig vom lokalen Kameraursprung. |
| `Action` | Spielerkennung, fortlaufende Eingabenummer und Wunsch wie Bewegen, Werkzeug einsetzen oder Kaufen. Der Host prüft und entscheidet. |
| `SurfaceHit` | Verursacher, Position, Form und maximal betroffene Fläche. Alle Werkzeuge und Maschinen liefern Treffer an genau eine Instanz von E06. |
| `ThawDelta` | Feld, geänderte Teilfläche, direkt freigelegte m², automatisch ergänzte m² und erstmaliger Abschluss. E06 ermittelt die Änderung, E07 bezahlt sie einmal. |
| `GameSnapshot`, `WorldDelta` | Vollständiger Host-Stand bei Beitritt und nummerierte Folgeänderungen. E11 überträgt sie, E09 und E10 zeigen sie an. E28 ergänzt die späteren Systeme. |
| Kaufauftrag | E14 zeigt Preise und leitet den Wunsch weiter. Der zuständige Fachbereich prüft Platz, Besitz oder Stufe. E07 bucht pro Auftrag genau einmal. |

**Grenze zwischen Einzelauftrag und Integration** · E11 darf mit einem vorgegebenen Weltstand arbeiten. Erst E13 verbindet den echten Atem mit Oberfläche, Konto und Netzwerk. Das gleiche Prinzip gilt für die Fahrzeugsteuerung in E20 und die konkreten Fahrzeuge in E21, E23 und E25. Die Kriterien beschreiben das erwartete Verhalten. Für die Prüftiefe gilt weiterhin [AGENTS.md](../AGENTS.md).
