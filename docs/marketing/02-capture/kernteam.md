# Aufnahmefenster für den echten Waldplaneten

**An das Kernteam · 30.12.2026 · E311.** Für den abschließenden Dreh brauchen wir den von euch geprüften Main-Stand, den zugehörigen Bank-Hash, das freigegebene Startprofil samt passendem Seed und ein kurzes exklusives GPU-Fenster. Bitte im normalen Spiel einen im Bild gültigen Bereich vom winterlichen Dorf zum freigelegten Gras zeigen. Die Aufnahmen werden im getrennten Marketing-Paket nachgestellt. Wir nehmen keine Spieländerungen vor und hängen keine Prüfaufträge an E250.

## Nachprüfung auf dem neueren Hauptstand

**Die früheren Compilerfehler sind für den Stand `1eaea12cb5c6d8ac5761a8cf4fc16d8e5343c874` überholt.** Für die Marketing-Regie war der Modulimport in der Archivkopie hinter das neue Attribut für das Windows-Subsystem zu setzen. Der Build `frost` auf diesem Pin ohne `--compat` ist in 15 min 19 s durchgelaufen. Die genauen Ergänzungen zur Regie und alle sechzehn Quellen stehen in `02-capture/build/frost/` in der internen Ablage. Das Produkt im Arbeitsbaum bleibt unverändert. Der [Befund des Kernteams](../../abnahme/E250-20261230-homebase-start.md) belegt denselben Fehler im unveränderten Programm.

- **Wiederholung im HD-Profil.** `frost01` startet mit neuem privatem Slot auf Small, Seed 42 und der verifizierten `frost19`-Bank. `NormalHomebasePlan::place` endet im Kameraarchiv in `examples/forest_planet_global_play.rs`, Zeile 1926, mit der fehlenden trockenen Stellfläche. Exit 101 nach 8,515 s, kein Filmframe. Der Prüfpunkt bleibt bestehen. Ein fehlgeschlagener Take steht ausschließlich im Arbeitsnachweis.
- **Herkunft.** In den beiden zugehörigen Bankpaaren änderte sich der Bodenshader `forest_preview/global_ground.wesl`. Die [Quellenprüfung](herkunft/README.md) deckt nun sechs Banken und 4.520 Einträge ab. Der Nachweis der realen Verwendung in einer laufenden Partie bleibt je Profil gesondert erforderlich.
- **Abgrenzung.** Zwei Standardprofile derselben Revision haben getrennte Manifeste. `frost19` enthält 779, `frostwald` 762 Einträge. Nur die erste Bank enthält die dreizehn HD-Bäume mit 39 Modellstufen und 15 Texturen. Ein funktionierendes Kompaktprofil ersetzt den fehlenden Start der Normalwelt nicht.

## Frühere Befunde zum Nachstellen

1. **Start des Beispiels.** `cargo rustc --release --locked --offline --example forest_planet_global_play` scheitert im unveränderten Stand `12d2b17411dbf30b3fe3e2b76d8170ad467c83f2` mit 21 Compilerfehlern. 11 betreffen fehlende `Instant`- und `Duration`-Typen in `examples/support/forest_session_industry_runtime.rs` ab Zeile 28. `forest_session_industry_scene.rs` 1725 verwendet `world.get` ohne Entity. Sechs Stellen in `src/forest_planet/global_paged_replica.rs` 164, 167 und 250 verlangen Display oder ToString für `ReplicaError`. Dazu kommen `&MarkStore` in `global_object_frost.rs` 1608 sowie die veränderlichen Ausleihen in `global_materials.rs` 306 und 336. Im früheren `546b4eb0` blockierten bereits E0061 und E0499. [Die Kompilierhilfen](prepare.py) greifen ausschließlich in zwei separaten, archivierten Vorabfassungen.
2. **Bankprüfung.** Auf `546b4eb0` ist `normal-station-hd-tracks-gas-generator` mit dem Manifest `0a6a24b2edb3d0ffc860ec2120198bb5e2a2d8f87c7e24e70e19c2ab71b0c8eb` geprüft. 779 Dateien, 39 Originalbaum-LODs, 15 Texturzuordnungen und 31 bestätigte Herkunftsketten. Status `assets_verified_only` und `release_approved = false`. Die beiden Generatorpfade mussten im externen Aufruf zur Quellensuche hinzugenommen werden. Die Inhalte kommen vollständig aus diesem Git-Stand.
3. **Einstieg.** Mit dieser V19-Bank und `--exe` der externen Kamerafassung, normaler HD-Station, Weather, Profil High und Seed 42 bricht der Aufbau in `examples/forest_planet_global_play.rs` 1736 ab. Die Prüfung `NormalHomebasePlan::place` meldet `no fully verified normal Homebase + dry coherent side-wing yard on frozen seed`. `winter01` (small), `winter02` (Größe nicht vorgegeben), `winter03` (medium) und `winter04` (large) endeten jeweils mit Code 101 und null Aufnahmen. Es gibt keine Umgehung dieser Prüfung. Für die HD-Aufnahmen ist eine bestätigte Position mit normaler Zufahrt nötig.
4. **Schnee und Boden.** In den bezahlten Kompaktpartien gibt es Gutschriften, deren gesamte Spur im Bild fehlt. Auf dem Weg nahe der Hütte in `zwei08` sehen beide die erste Öffnung. Die beiden späteren Stellen bleiben trotz einer positiven Antwort weitgehend weiß. Bei längeren Fahrten stoppt die Schutzprüfung mit `exact snow contour regression` u. a. für Chunk 353 und 297. In `glut6p` schneidet eine dreieckige Kante den zweiten Teil der Spur ab. `glut5p` endet mit einer geraden Kante. Diese beiden Takes sind verworfen. Referenz für die gewünschte Wirkung ist `halm01` 251–305.
5. **Bewohner.** Die echte rote Katze hat in der Gesamtprobe einen funktionierenden Tagesablauf. Für die normale Feldbuchpartie fehlt die bestätigte Einbindung der Wohnszene. Gewünscht ist die aktive Wohnszene ohne Sandbox und ohne freigeschaltete Beispiel-Flotte. Bis dahin bleibt sie eine getrennte [Motivstudie](director/home.md).
6. **Industrie.** Bitte im freigegebenen Profil die sichtbare, bezahlte Arbeit beider Robotergrößen mit Auftrag und Energiezustand sowie eine Fahrzeugfahrt ermöglichen. Auf dem separaten älteren Feldbuch-Stand `cb182690` gibt es die bezahlte Wirtschaft. Dessen Aufnahme liefert keine Aussage zu E288, Versorgung oder HD-Station. Bei `eisern14` wurde der Kauf bestätigt, der atomare Austausch der Filmkopie dann unter Windows mit Fehler 5 abgelehnt. Die alte Datei blieb intakt. Die Wiederholung aus `eisern13` als `eisern14b` hat mit identischer Abrechnung, erfolgreicher Speichermeldung und geändertem Hash funktioniert.

## Nur zur Reproduktion der Bankprüfung

Im sauberen Arbeitsbaum von `546b4eb0`. `$out` ist ein neuer externer Ausgabeordner. Der Block setzt die Suchliste nur während dieses Python-Prozesses.

```powershell
$pin = git rev-parse 546b4eb0
$probe = "import sys; sys.path.insert(0,'tools'); import forest_fleet_assets as f; f.base.EXTRA_ROOTS += tuple(sorted(f.base.GENERATOR_ASSETS)); f.main()"
python -B -c $probe --out $out --rev $pin --fieldbook --weather --owner-trees --gas-generator
python -B -c $probe --out $out --rev $pin --fieldbook --weather --owner-trees --gas-generator --verify-only
python -B tools/forest_candidate_assets.py --repo . --source-commit $pin --manifest "$out/forest/asset-manifest.json" --owner-trees --release-contract normal-station-hd-tracks-gas-generator
```

Die Assetprüfung ist getrennt von Start, Sichtbarkeit, Akustik und Produktfreigabe. Die [Aufnahmeanleitung](werkstatt.md) benennt alle abweichenden Quellen der internen Schnittfassungen. Bis zur neuen Abnahme bleiben externe Nutzung und Veröffentlichung gesperrt.
