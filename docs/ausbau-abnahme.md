# E62 – Ausbauabnahme: Stand 26.12.2026

**Offen: gemeinsamer externer Playtest auf zwei getrennten Rechnern.** Keine erfundenen Zeiten, FPS oder Hörurteile.

## Technisch umgesetzt und integriert
Alle sechs Arbeitspakete (E32–E60 und E63–E68, insgesamt 35 Implementierungsaufträge):
- Lunex-Menü, Fortsetzen/Koop, Shop, HUD, Einstellungen, Lauf-/Sprungsteuerung.
- Spieler, Handschuhe, Werkzeuge, Transport-/Arbeitsfahrzeuge, Bots, Versorgung, GLB-Registry und LOD.
- Mixer, Menü-/Werkzeug-/Weltklänge, Eis- und Werkzeugfeedback, Feldabschluss, Orientierungs-Pings, erster Kauf, Sieg.
- Firing-Order-Motorklang für fünf Fahrzeuge, 56 erzeugte PCM-WAVs, zustandsabhängiger Motorloop-Mix, dokumentierte Offline-Hörprobe.

## Verifiziert
- Finaler Rust-Testlauf: 96 Tests, 93 bestanden, 0 fehlgeschlagen, 3 bewusst ignoriert. Finaler optimierter Dev-Build erfolgreich.
- Tatsächlicher Bevy-Import/GPU-Render von 40 GLBs; weitere 7 überarbeitete Skinned-Modelle und 9 korrigierte Ansichten erfolgreich gerendert. Kontaktbögen stehen in assets/models; statische Modelle sind kein Nachweis für dynamische Kollisionsfreiheit.
- Menüs 720p und Ultrawide tatsächlich gerendert. Finaler Solo-Demo-Start beendet sich erfolgreich; siehe ausbau-bilder.
- Separater älterer V1-Testspielstand tatsächlich geladen und in neue Datei gespeichert; persönlicher Spielstand unberührt.
- Lokales WebSocket-Host/Gast, Sprung, Rejoin, Kaufquittungen, Fortschritt, Mehrfachtreffer, Mixer-/Quellenplanung und Pings automatisiert geprüft.
- Audioassets technisch auf PCM, Pegel, Schleifen und Quellen geprüft. Keine subjektive Hörabnahme auf Kopfhörern/Lautsprechern.

## Ticketübersicht
E32, E35, E38, E39, E48, E52, E55 und E57: technische Einzelabnahme abgeschlossen; gemeinsame dynamische Sicht-/Hörabnahme verbleibt in E62.
Andere Implementierungstickets: Code/Assets integriert; individueller interaktiver Abnahmenachweis noch offen. E61 und E62 bleiben offen.

## Ausstehender Testplan
- E33–E37: Menüs per Maus/Tastatur, Fokus/gesperrte Aktionen/oberster Dialog, Fortsetzen, Einladungen und Pausen.
- E40–E47, E56, E59: in echter Bewegung Hand/Griff, Sitz/Pilot, Düse und Anschluss, Feldkontakt, LOD und Perspektive testen; sichtbare Fehler mit Screenshot und Repro zu beheben.
- E49–E51, E63–E68: fünf Antriebe in Ruhe, Lastwechsel, Vorbeifahrt, Einstieg, volle Flotte, lokale Regler und Ausstieg hörend überprüfen. Kein Menschenurteil aus Wellenform ableiten.
- E53–E55, E57–E60: dynamisches Feedback, Orientierung, erste Anschaffung und Sieg gemeinsam erleben; keine doppelten Boni / alten Weltquellen nach Rejoin.
- Normalrunde und späte Maschinenrunde getrennt protokollieren: Zeiten bis Upgrades, FPS bei voller Flotte, Bedienprobleme, Saves, externen Tunnel; derzeit keine externe Messung.