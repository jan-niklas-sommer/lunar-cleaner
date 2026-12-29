# Übergabe an Lasses Dot

[Vergleichsszene und Startbefehle](README.md) · [Geänderte Dateien](dateien.txt) · [Technische Schnittstellen](schnittstellen.md) · [GPU und Überzeichnung](leistung.md) · [Prüfprotokoll](beleg.txt)

| Stand | Wert |
| --- | --- |
| Branch | `origin/feature/frozen-world-ice-shell` |
| Gemeinsamer Ausgangspunkt | `054a04f8c56d0b20c93645d45f7ea7d29c81b1ef` |
| Implementierung einschließlich Tests und Aufnahmeprogramm | `b35126a4cc24ff074ad0fa30bc880b550934acf0` |
| Geprüfter Hauptstand | `e36c79a6647674061d4fcde4e69436638140ddae` |
| Zuständigkeit | Lasses Dot prüft und integriert. Die Übergabe liegt auf dem Feature-Branch. Es gab keinen Merge und keinen Push auf `main`. |

## Anschluss auf dem Hauptstand

1. `git fetch origin main feature/frozen-world-ice-shell` ausführen. `git merge-base --is-ancestor b35126a4cc24ff074ad0fa30bc880b550934acf0 origin/feature/frozen-world-ice-shell` muss erfolgreich sein. Den [Pfadumfang](dateien.txt) und die aktuellen Reservierungen prüfen. Die Nachricht [für Doti](../../koordination/frozen-world-ice-shell.json) gehört zum externen Branch. Die beiden Teampostfächer und die Slots auf dem Hauptstand bleiben in der Verantwortung der jeweiligen Hauptagenten.
2. Den vollständigen Feature-Branch im eigenen Integrationszweig prüfen. `391d3422` platziert die Materialdeklaration so, dass sich die Dekorüberblendung einfügen lässt. Beide Pfade in `global_decor_render.rs` erhalten. In `global_building_frost_deform.rs` bleiben die Dachabläufe und `ice_shell::Coatings` nebeneinander bestehen. Die Gameplay- und Netzwerkmodule benötigen keine zweite Schmelzberechnung.
3. Der reguläre Materialaufbau installiert die Darstellung. Die vorhandene Objektsynchronisation führt sie nach dem Abgleich der bestätigten Marken nach. Das Asset-Paket mit dem neuen `assets/forest_preview/ice_shell.wesl` und der aktualisierten `assets/balancing.toml` aus demselben Stand neu erstellen. `python -B tools/balancing.py --eishaut` zeigt die tatsächlichen Dicken und Blendbereiche. Im regulären Spiel alle `FOREST_ICE_*`-Prüfschalter weglassen.
4. Für die neueren Aufrufer im Zuständigkeitsbereich von Doti liegt ein [Anschlussvorschlag](anschluss.diff) bei. Er wirkt erst, wenn der Integrator ihn anwendet. Im Integrationszweig zunächst `git apply --check docs/abnahme/ice-shell/anschluss.diff` verwenden, dann die Änderungen fachlich prüfen und mit `git apply docs/abnahme/ice-shell/anschluss.diff` übernehmen. Der Vorschlag berührt ausschließlich die vier unten genannten Aufrufer in `examples/support/`. Die Quelldateien selbst wurden auf dem Feature-Branch nicht geändert.
5. Die Modell- und Spieltests unten durchführen. Bei der gemeinsamen Abnahme die Sequenz aus [Dorf 353](README.md) mit einem teilweise freigelegten Baum und einer Wand wiederholen. Dabei muss die alte ausgeblendete LOD-Szene für Treffer gesperrt bleiben. Erst nach vollständigem Rückzug dürfen Zweige frei schwingen oder Pollen erscheinen. Dieselbe Bindung nach dem Wiedereinstieg prüfen.

| Aufrufer | Zusätzliche Bedingung |
| --- | --- |
| `forest_session_visuals.rs` | Bei der Freigabe der lebenden Vegetation `visuals.buildings.original_ice_clear(world,id,scene,frame,stamp)` mit den vorhandenen Kappen- und Zapfenbedingungen verknüpfen. Den gleichen Darsteller an die Pollenprüfung übergeben. |
| `forest_session_pollen.rs` | Neben `exposed_cap` die aktuelle bestätigte Freigabe desselben Buschs prüfen. |
| `forest_session_decor_fade.rs` | In `cleared` die aktive Szene mit `c.frame` und `c.key.marks` prüfen. Die alte Szene bleibt rein optisch. Keine zweite Eishaut, keine Kopie eines Kontakttags oder der Distanzmaske anlegen. |
| `forest_heat_volume.rs` | Sowohl am ursprünglichen Pflanzenmesh als auch am Kronennachweis die Eisschicht derselben Szene und Revision berücksichtigen. |

## Rückmeldung zu `doti-4990907994d7`

Die Prüfung läuft über `active_geometry`, `frost_contact_tag` und den aktuellen Dreieckskontakt. Am Felsen 23199753 hat der aktive Kontakt `VegetationSnow` nachweislich genau eine Marke für den ersten Atemstoß verändert. Der Messpunkt ging auf null. Das ist ein ortsgebundener Nachweis für dieses Objekt. Andere Modelle erhalten dadurch keine pauschale Scannerfreigabe. Der Scanner muss immer die aktive, adressierbare Fläche und den bestehenden Blocker berücksichtigen. Farbton, optisches Alpha und Fernraster liefern keine verlässliche Aussage über ein Ziel. Die Wandprobe ist [mit beiden Strahlen protokolliert](beleg.txt).

## Abgleich mit dem Hauptstand

Der vollständige Quellunterschied des Feature-Branches ließ sich auf einen isolierten Export von `e36c79a6` mit `git apply --check` anwenden. Die Reservierungsprüfung ergab keine Überschneidungen. Der kombinierte Stand mit `391d3422` bestand `cargo check --locked --offline --example forest_planet_global_play` sowohl allein als auch mit [den vier Anschlussstellen](anschluss.diff). Der abschließende Durchlauf mit `b35126a4` und allen vier Anschlüssen bestand denselben Compilercheck. Der Vorschlag ließ sich in dieser Kopie auch rückwärts prüfen. Beim erneuten Abgleich mit `6e200fc5f7464427250015e0333e61a350d8993b` ließen sich sowohl der Gesamtpatch aus `b35126a4` als auch der separate Anschlussvorschlag mit `git apply --check` bestätigen. Es gab keine Überschneidung mit aktiven Reservierungen. Diese letzte Prüfung war ein Patchvergleich. Es wurde kein fremder Worktree benutzt. Die nativen Fotos und Messungen stammen vom Feature-Zweig.

## Prüfung der ersten Trefferbilder

Beim ersten Wechsel vom geteilten zum bearbeiteten Mesh fehlte in der ursprünglichen Aufnahme stellenweise für genau ein Bild die ganze Schicht. Der [Bildfolgentest](../../../tools/ice_shell/film.py) meldete sechs auffällige Stellen im damaligen Durchlauf. `b35126a4` ordnet die Mesh-Veröffentlichung hinter der nativen Objektsynchronisation im selben Frame an. Die neuen Aufnahmen umfassen 252 Bilder aus der Tagesroute und 65 aus der Abendroute. Der Test fand in den elf Sequenzen mit je 25 Schmelzbildern keinen solchen Sprung mehr. Die ersten Bilder von Stamm, Fassade und Abendgruppe wurden zusätzlich nebeneinander geprüft. Alle 48 bzw. 14 Ereignisse für Treffer, Meldungen, Wand und Rückkehr stimmten mit dem Referenzablauf überein, abgesehen von laufzeitgebundenen Entity-Nummern. Die beiden Videos wurden vollständig dekodiert, mit 639 und 151 Bildern.

## Prüfstand

- `forest_global_building_frost_deform_cpu` auf `391d3422` ergab 114 bestandene Tests. Zwei separat gestartete Originalmodelltests liefen je einmal mit den regulären und den HD-Quellen durch. Pro Auswahl wurden 78 Natur- und 24 Gebäude-GLBs geprüft. Der große UFO-Flächentest bleibt Teil der gemeinsamen E250-Prüfung.
- `forest_global_object_heat_cpu` und `forest_global_object_replica_cpu` lieferten 118 und 133 bestandene Tests. Der jeweilige große Flächentest wurde ausgelassen. Die gezielte native Testsuite auf `391d3422` bestand 23 Tests einschließlich Dach-, Wand-, UFO- und Baumtreffern. Die zwei separaten GLB-Tests sind oben erfasst. Der Kompatibilitätstest für die positionelle Serialisierung des Balancings bestand.
- Die lokale TCP-Probe `real_solo_roof_scene_heat_and_ground_share_checkpoint_authority` bestand mit echtem Försterdach, 28 verbrauchten Objektimpulsen, 20 Änderungen, null Objektauszahlung, atomarem Checkpoint und Wiedereinstieg mit Revision 14. Es gab keine gemeinsame Sitzung auf zwei Rechnern.
- Die [Außenprüfung](exterior.md) fand bei 97.600 Innenraumtreffern keine Eisschicht und bei 1.674 abgetasteten Türstellungen keine Überschneidung. Die Stichproben begrenzen die Aussage auf diese Modelle und Bewegungen.
- Auf einer RTX 2070 SUPER betrug die mittlere der elf Differenzen der GPU-Mediane auf Low +0,107 ms, Medium +0,497 ms und High +0,399 ms. Bei der großen Fassade stieg der GPU-Median um bis zu 1,083 ms. [Alle 33 Paare, Zählerlücken und Rohdaten](leistung.md) liegen bei. Die sechs Läufe fanden vor der Ergänzung der Freigabeabfrage und der Korrektur der Asset-Reihenfolge statt.

```powershell
$env:FOREST_ASSET_ROOT = $paket
cargo test --locked --example forest_global_building_frost_deform_cpu
cargo test --locked --example forest_global_building_frost_deform_cpu -- all_lods_keep_valid_ice_surfaces --ignored --nocapture
cargo test --locked --example forest_global_object_heat_cpu --example forest_global_object_replica_cpu
cargo test --locked --example forest_global_session_cpu -- real_solo_roof_scene_heat_and_ground_share_checkpoint_authority --nocapture
cargo test --locked --example forest_planet_global_play -- ice_ vehicle_auto_targets_authored_roof_and_respects_wall_without_payout vehicle_auto_targets_live_tree_cap_before_ground_once_without_payment ufo_hits_a_real_roof_from_above_and_the_side_once_without_double_payment
cargo test --locked --bin eisplanet -- ice_settings_are_validated_without_changing_the_positional_profile
```

`$paket` stammt aus der [Startanleitung](README.md). Für den HD-Quellentest ein zweites Paket in einem eigenen Ordner mit `--owner-trees --fieldbook --weather` erstellen, mit denselben Optionen und `--verify-only` prüfen, `FOREST_ASSET_ROOT` darauf setzen und den zweiten Testbefehl wiederholen.

## Grenzen

Die reguläre Auswahl ist nativ dokumentiert. Das HD-Paket mit 722 Dateien wurde gegen Git geprüft und durchlief die Geometrietests. Der native Start über die normale Heimatbasis mit HD-Bäumen brach auf der Feature-Basis bei Seed 42 und Radius 2.000 m in `NormalHomebasePlan::place` vor der Darstellung ab. Die Prüfung fand keinen vollständig bestätigten trockenen Hof mit Seitenflügel. Die Platzierungsregel blieb unverändert. Die HD-Bildabnahme und der gemeinsame Zwei-Rechner-Nachweis bleiben offen. Diese Übergabe ändert keinen E250-Ticketstatus.
