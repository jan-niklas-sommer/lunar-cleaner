# Übergabe an Lasses Dot

[Vergleichsszene und Startbefehle](README.md) · [Geänderte Dateien](dateien.txt) · [Technische Schnittstellen](schnittstellen.md) · [GPU und Überzeichnung](leistung.md) · [Prüfprotokoll](beleg.txt)

| Stand | Wert |
| --- | --- |
| Feature-Branch mit Belegen | `feature/frozen-world-ice-shell` bei `51b9ec9ecc328578406aa1168c14e3eaff159bdb` |
| Gemeinsamer Ausgangspunkt | `054a04f8c56d0b20c93645d45f7ea7d29c81b1ef` |
| Implementierung einschließlich Tests und Aufnahmeprogramm | `b35126a4cc24ff074ad0fa30bc880b550934acf0` |
| Anschluss an die neueren Aufrufer | `713452988e9c643096a2a1d8bafbb93d69db893b` |
| Zusammengeführter Stand für die Integrationsprüfung | `04f5ea61542c1937aaba1b83ef47c3c527603285` auf `dd75ef7325b2e2e4bd25058b77751620e0fea5d5` |

## Anschluss auf dem Hauptstand

Die vier ursprünglich [vorgeschlagenen Änderungen](anschluss.diff) sind integriert. Die Diff-Datei dient als historischer Beleg. Kein weiterer Patch ist nötig. Die Objektsynchronisation verwendet nach wie vor die bestätigten Marken. Die Dachabläufe und `ice_shell::Coatings` bestehen nebeneinander. Die ursprüngliche Übergabe und der Abschluss der Integration stehen in der [Nachricht für Doti](../../koordination/frozen-world-ice-shell.json).

Der native Einstieg übergibt den bereits gebundenen `NATIVE_ASSET_ROOT` an `global_materials::install_ice`. Für die Eisschicht wird kein zweites Mal ein Pfad aus der Umgebung gewählt. Das Asset-Paket mit `assets/forest_preview/ice_shell.wesl` und `assets/balancing.toml` aus demselben Stand [neu erstellen und verifizieren](README.md). `python -B tools/balancing.py --eishaut` zeigt Dicken und Blendbereiche. Im regulären Spiel bleiben die Schalter `FOREST_ICE_*` aus.

| Aufrufer | Integriertes Verhalten |
| --- | --- |
| `forest_session_visuals.rs` | Für bewegte Vegetation prüft `visuals.buildings.original_ice_clear(world,id,scene,frame,stamp)` dieselbe aktive Instanz wie die Kappen- und Zapfenabfrage. |
| `forest_session_pollen.rs` | Pollen erfordern neben `exposed_cap` die aktuelle bestätigte Freigabe desselben Buschs. |
| `forest_session_decor_fade.rs` | `cleared` prüft die aktive Szene mit `c.frame` und `c.key.marks`. Die alte Szene bleibt rein optisch und erhält keine Frostkontakte. |
| `forest_heat_volume.rs` | Sowohl am ursprünglichen Pflanzenmesh als auch am Kronennachweis muss die Eisschicht derselben Szene und Revision freigelegt sein. |
| `forest_session_terrain_fade.rs`, `forest_session_decor_fade.rs` und `fleet/art_lod_fade.rs` | Die Prüfung fremder Überblendungen lässt ausschließlich die vom Eisdarsteller ausgegebenen, aktuellen Nah- und Fernbereiche zusätzlich passieren. Fremde Bereiche bleiben gesperrt. |

Die sechs möglichen Eisbereiche über die drei Qualitätsstufen teilen sich den endlichen Vorrat der GPU mit den 32 diskreten Überblendungswerten aus E256. Die Zahl der Instanzen verändert diese Obergrenze nicht. `owns_ice_range` vergleicht die Entity, den ausgegebenen Materialhandle und das aktuelle Intervall. Pro Objekt werden keine neuen Entfernungswerte erzeugt.

Bei der gemeinsamen Prüfung die Sequenz aus [Dorf 353](README.md) mit einem teilweise freigelegten Baum und einer Wand wiederholen. Dabei muss die alte ausgeblendete LOD-Szene für Treffer gesperrt bleiben. Erst nach vollständigem Rückzug dürfen Zweige frei schwingen oder Pollen erscheinen. Dieselbe Bindung nach dem Wiedereinstieg prüfen.

## Rückmeldung zu `doti-4990907994d7`

Die Prüfung läuft über `active_geometry`, `frost_contact_tag` und den aktuellen Dreieckskontakt. Am Felsen 23199753 hat der aktive Kontakt `VegetationSnow` nachweislich genau eine Marke für den ersten Atemstoß verändert. Der Messpunkt ging auf null. Das ist ein ortsgebundener Nachweis für dieses Objekt. Andere Modelle erhalten dadurch keine pauschale Scannerfreigabe. Der Scanner muss immer die aktive, adressierbare Fläche und den bestehenden Blocker berücksichtigen. Farbton, optisches Alpha und Fernraster liefern keine verlässliche Aussage über ein Ziel. Die Wandprobe ist [mit beiden Strahlen protokolliert](beleg.txt).

## Vorprüfung auf dem Feature-Branch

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
cargo test --locked --example forest_planet_global_play -- ice_ exact_finite_lifetime_levels_and_cpu_visibility vehicle_auto_targets_authored_roof_and_respects_wall_without_payout vehicle_auto_targets_live_tree_cap_before_ground_once_without_payment ufo_hits_a_real_roof_from_above_and_the_side_once_without_double_payment
cargo test --locked --bin eisplanet -- ice_settings_are_validated_without_changing_the_positional_profile
```

`$paket` stammt aus der [Startanleitung](README.md). Für den HD-Quellentest ein zweites Paket in einem eigenen Ordner mit `--owner-trees --fieldbook --weather` erstellen, mit denselben Optionen und `--verify-only` prüfen, `FOREST_ASSET_ROOT` darauf setzen und den zweiten Testbefehl wiederholen.

## Grenzen

Die reguläre Auswahl ist nativ dokumentiert. Das HD-Paket mit 722 Dateien wurde gegen Git geprüft und durchlief die Geometrietests. Der native Start über die normale Heimatbasis mit HD-Bäumen brach auf der Feature-Basis bei Seed 42 und Radius 2.000 m in `NormalHomebasePlan::place` vor der Darstellung ab. Die Prüfung fand keinen vollständig bestätigten trockenen Hof mit Seitenflügel. Die Platzierungsregel blieb unverändert. Die HD-Bildabnahme und der gemeinsame Zwei-Rechner-Nachweis bleiben offen. Diese Übergabe ändert keinen E250-Ticketstatus.
