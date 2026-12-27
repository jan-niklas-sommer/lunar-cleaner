# E237 – Native Menüwege, Cozy-Feldbuch

## Vorher / nachher

Ausgang 94613cc + E156/E158 Live-Adapter: Home zeigte auf derselben Ebene Direktstart, Legacy-Spiel, Freeplay/Sandbox, sämtliche Slots, Host und Join. Slot-Klick war sofortiger Ladeauftrag. Pause reihte Aktionsknöpfe und Verbindungshilfe zusammen. Einstellungen hatten sechs vermischte Gruppen. Esc zurück nutzte nur eine generische Homepage.

| Ziel (ab Home) | Vorher | Jetzt: bewusste Aktivierungen, nicht Scroll/Tab |
| --- | --- | --- |
| gespeicherte Solowelt spielen | 1 direkter Slot-Klick | Einzelspieler → auswählen → Spielen (2–3; sinnvolle Voreinstellung) |
| neue Kampagne | 1 direkter Start | Einzelspieler → Neue Welt → Kampagne (3) |
| Freeplay | direkt Editor | Einzelspieler → Neue Welt → Weltregeln → bestehender Editor bestätigen (4 inkl. letzter Bestätigung) |
| Sandbox | direkt Editor, isoliert | derselbe Weg; isoliertes Testprofil bleibt Pflicht, sonst sichtbarer deaktivierter Zustand |
| Koop-Host | Host → Start/Slot | Koop → eigene Welt hosten → ausgewählten Slot oder Neue Welt / Modus (3–4) |
| Koop-Gast | Join → Adresse/Code → Join | Koop → Einladung → Adresse/Code → Join (3) |
| Einstellungen | 1 | 1; echte 23 Optionen, 5 vertraute Kategorien, responsive native 2-Spalten-Karten, feste Kopf-/Fußzeile und alter Apply/Cancel-Vertrag |
| Pause | verstreute Zeile | mittiger bestehender Cozy Shell, Fortsetzen / Einstellungen / Speichern / Verlassen; Host-Invite und Journal/Forschung/Galerie als weitere Aktionen |
| Zurück | Home oder Pause | exakte Elternseite; Editor-Ausgang und Modale zurück zum auslösenden Widget |

## Tatsächliche Integration

`menu::navigation::HomePage` leitet die echte `session`-UI; nur deren bisheriger Handler schreibt `NetRequests`, ruft `LocalRoundPlan`/FreeplayEditor auf, speichert lokale Einstellungen oder zeigt Report/Journal/Forschung. Gleicher Lunex Shell, vorhandene papierfarbene Art, Fonts und Heizroboter; keine Minecraft-Assets. Der bestehende reale Stationskamera-Hintergrund bleibt erhalten. Der Menü-Shell ist mittig. Weltenlisteninhalt scrollt; die drei Aktionen für ausgewählte Welt/Neue Welt/Zurück bleiben als feste Fußgruppe außerhalb der ScrollArea erreichbar. Eine ausgewählte Zeile startet nichts. Es gibt keinen Löschen-Button: die vorhandene Save-Schnittstelle bietet noch keinen sicheren angeforderten Löschvertrag, daher kein riskanter Ersatz. Neue explizite Welten besitzen ihre eigene ID; kein Überschreiben des Altspiels. Seed ist optional, 0..u64::MAX, ungültige Einträge blockieren Start (wie Port). Enter in Seed/Port ist **kein** Startauftrag. Editor-Preview und isolierte Sandbox bleiben E158. Host-/Guest-Status und existierende Einladungs-/Reconnect-Pfade bleiben unverändert. Gast hat keine Save-Aktion. Save und bestätigtes Leave bleiben bewusst getrennt, weil `Save{exit_after:true}` im bestehenden Worker den Prozess beendet, nicht nur ins Hauptmenü zurückkehrt; kein heuristisches Parsen seiner Async-Statusmeldung. Hinweis auf Speicherbestätigung vor Leave. Kein Gast-Netzpause-Befehl. Die UI-Eingänge priorisieren gültiges Back; Queue verarbeitet genau eine Aktion je Frame und ignoriert alte Route/Modale. Ein Back bei Dateibrowsing erzeugt keinen NetRequest; Join-Abbruch und wartende Hostverbindung nutzen den bestehenden Leave-Request. Galerie erscheint nur mit tatsächlicher `AchievementGallery` Ressource (E164); keine Fake-Erfolge.

## Quellen und Grenzen der Weltenliste

Die bereits bounded `save::mode_slots` liefert echte filename-ID/Modus-Slots (max. 64), sortiert nach letzter Änderung. Wir nutzen zusätzlich deren reguläre Header-Prüfung und mtime; beschädigte/unlesbare Einträge nicht ladbar. Volle Save-/Regel-/Identitätsprüfung bleibt beim tatsächlichen Load. Legacy ist ausdrücklich nicht als offizieller Modus bezeichnet. Der Name 'Welt <8 ID-Zeichen>' ist ein klarer, stabiler Slot-Bezeichner, kein erfundener Nutzername. Wo der Header keinen Fortschritt enthält, steht ausdrücklich 'Fortschritt beim Laden geprüft' statt einer geratenen Zahl; 64 große Volumen-Saves werden keinesfalls für den Menüaufbau dekodiert. `WorldListMetadata` ist ein optionaler Save-seitiger Vertrag für echten, bereits validierten Namen und Fortschritt (Basis-Punkte) passend zur exakten Slot-ID und mtime; fehlende/stale Cache-Daten werden nicht angezeigt. Noch kein neuer Save-Schema-/Metadatenschreiber in diesem UI-Ticket; vollständiger Fortschritts-/Name-Nachweis bleibt offenes Gate.

## Prüfnachweis und Restgates

In der isolierten E237-Branch wurden neue echte native ECS-UI-Regressionen ergänzt: `e237_native_world_list_create_seed_and_single_back_edge`, `e237_world_selection_dispatches_only_the_selected_mode_slot`, `e237_every_page_has_one_parent_and_no_cycles`, `e237_preview_requires_exact_file_stamp_and_slot`; die bisherigen E191/E156/E158 Befundtests navigieren die neuen Seiten statt die alten Direktstarts. Fünf Kategorien statt sechs; alle 23 tatsächlichen Settings und alle 6 Audiovorschauen bleiben. `rustfmt --edition 2024 --config skip_children=true --emit stdout src/ui/session.rs` nur Parser und `git diff --check` geprüft. Zentraler Cargo-Test bei Integration; keine eigene parallele Cargo/GPU-Last. Native 720p DE/EN, 16:9/Ultrawide, tatsächlicher Controller, Settings, Host/Join/Leave und WorldEditor sichtbar prüfen; bestehende Review-Treiber müssen auf neue Home-Routen aktiviert werden (`src/review_ui.rs`, `src/e191_pair_review.rs`, `src/models/home_base/review.rs`, außerhalb reservierter Pfade). Keine neuen Renders oder Native-Belege behauptet. E33/E191/E158 und physischer Koop bleiben formale Gates; E237 bleibt offen. Optionale benannte Welten/Progress-Cache und sicherer Lösch-/Save-and-return-Adapter sind explizite Save-Team-Anschlüsse, keine stillen Ersatzlösungen.
