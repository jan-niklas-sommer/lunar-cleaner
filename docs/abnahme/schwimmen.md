# Schwimmen im Entenring – Abnahme

**Ergebnis:** Wer in einen See läuft oder fällt, wird von einem gelben Entenring getragen, paddelt vorwärts und treibt im Stand. Solo, Host und Gast nutzen dieselbe Bewegung. Der Winteranzug bleibt an.

## Verhalten

- Vorher waren Seen geschlossene Ufer: Man blieb am Rand stehen. Jetzt wird das Gehen mit der Wassertiefe langsamer, ab `schwimmtiefe_m` trägt der Ring. Zurück am flachen Ufer steht man wieder auf den Füßen.
- Der Körper neigt sich beim Paddeln höchstens 21° nach vorn. Der Ring hält Bauch und Brust oben, waagerecht ginge das nicht.
- Beide Hände paddeln, deshalb ruhen Werkzeug und Wärme im Wasser. Beim Host gilt das auch für den Gast.
- Alle Spielwerte stehen in `assets/balancing.toml` unter `[schwimmen]`.
- Kein neues Netzwerkfeld: Jeder Rechner leitet das Schwimmen aus der bestätigten Körperhaltung und dem Gelände ab.

## Aufbau

- `src/forest_planet/global_movement.rs`: Auftrieb, Tempo, Ein- und Ausstieg.
- `src/forest_planet/global_swim_pose.rs`: Haltungen, gleich gerechnet wie `art/claude-cozy/figur/schwimmposen.py`.
- `src/forest_planet/global_swim_view.rs`, `examples/support/forest_swim_view.rs`: Figur, Ring, Ich-Ansicht, Wasserringe.
- Partnerfigur: Ist `forest_session_remote_player.rs` aktiv, behält sie Ort, Gang, Detailstufen und Sitz. Darüber kommen nur Wasserhaltung und Ring. In einfachen Sitzungen zeichnet die Schwimmdarstellung den Partner selbst.

## Geprüft am 29.12.2026 (Windows, RTX 2070 SUPER, 1280 × 720)

| Prüfung | Ergebnis |
|---|---|
| Ich-Ansicht: Ufer, Paddeln, Treiben, Blick nach unten | [ich.jpg](schwimmen/ich.jpg) |
| Von außen: Treiben und Paddeln | [aussen.jpg](schwimmen/aussen.jpg) |
| Host und Gast sehen einander, zwei Programme auf einem Rechner | [koop.jpg](schwimmen/koop.jpg) |
| Abstand zu Ring über einen ganzen Zug (`schwimmposen.py`) | Figur mindestens 3,8 mm, Ich-Hände 23,9 mm |
| Echtes Ufer: hineinwaten, treiben, paddeln, hinauslaufen | Test bestanden |
| Fall aus 3 m bei 5 bis 144 Bildern je Sekunde | gleiche Schwimmhöhe, Augen über Wasser |

Prüfroute: `FOREST_SWIM_PROOF=<Ordner>`, dazu optional `FOREST_SESSION_ROLE`. `FOREST_SWIM_PROOF_BOOK=1` nimmt die Partnerfigur der Feldbuch-Darstellung. Die Route nutzt nur gewöhnliche Eingaben.

Dabei behoben: Die Gast-Kamera wurde erst nach dem Aufbau der Schattenstufen eingeschaltet, dadurch stürzte der Gast beim Start im Renderer ab. Stehen beide auf demselben Fleck, sah man außerdem von innen in den Kopf der Partnerfigur.

## Offen

- Kein Lauf auf zwei getrennten Rechnern.
- Kein Platsch- und Paddelgeräusch.
- Schwimmen im vollständigen Feldbuch-Modus nicht durchgespielt. Der Modus startet, seine Partnerfigur wurde über die Prüfroute geprüft.
- Fremd und schon auf `main`: `deferred_cap_refines_after_budget_returns` (Schneekappen) schlägt fehl. Der Speichertest `atomic_write_uses_own_temp…` stolpert nur, wenn viele Prüfprogramme gleichzeitig laufen; einzeln besteht er.
- Ultrawide und Leistung nicht gemessen. Playtest-Feedback ausstehend.
