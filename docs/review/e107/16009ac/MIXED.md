# E107: native Biome-Mischzone über eine echte Feldgrenze

**Teilabnahme, visuelle Restarbeit offen.** Integrierter Windows-Spielbuild `16009ac`, SHA-256 `FA93DEA372248DA9A93D4971BDEEF9A008001B9BE19F74D8053BB515F4A36168`. Seed 42, normaler R=2000-m-Volumenplanet, drei getrennte Solo-Prozesse, jeweils 720 dargestellte Review-Frames bei 1280 × 720, isolierte Speicherorte. Der zentrale Integrationslauf meldet 355 bestandene Tests, 0 Fehler und 9 ignorierte Tests; darunter `review_ui::volume_review::mixed_review::tests::real_seed42_cross_hex_ecotone_raster_free_climate_and_both_released`. Die Aufnahmen stammen aus dem genau bezeichneten nativen Lauf, nicht aus diesem CPU-Test.

## Echter Aufbau

`src/review_mixed_biomes.rs` sucht auf dem unveränderten Seed zwei existente Naturkandidaten mit abweichenden realen Biomen in benachbarten Feldern, ähnlichen Klimaprofilen und disjunkten, skalierten Modell-Freiräumen. Die Review-Hitze räumt danach einen realen Arbeitskreis über die E97/E101-Volumensimulation ab; keine erzeugten Ersatzpflanzen, kein manuelles Setzen von `Released`, kein vorgetäuschtes Guthaben. Die Beschleunigung der Arbeit ist ausdrücklich die isolierte Review-Fixture und keine normale Spielzeit. Die Kameraansichten `ground` und `flight` sind festgelegte Review-Perspektiven, keine kontinuierliche Bewegung oder Landung.

| Kandidat | Feld | Habitat / GLB | reale Freigabe und Platzierung |
|---|---:|---|---|
| `face=2,x=1030,y=822` | 899 | Nadelwald / `birch_a` | Baum, Freiraumradius 2,0678 m, Maßstab 1,19555, 2 Meshteile |
| `face=2,x=1032,y=824` | 881 | Hochgebirge / `stone_cluster` | Fels, Freiraumradius 1,4897 m, Maßstab 1,18983, 1 Meshteil |

Die Biome-Gewichte beider Kandidaten sind gemischt, nicht als Hex-Biom gespeichert. Der Abstand beträgt 5,441719 m, der tatsächliche Freilegungsradius 7,245405 m. Auf der Verbindung ist die größte aufeinanderfolgende Gewichtsdifferenz (L1) 0,000487523. Die über die echte Grenze bis auf 0,000000324352 m eingegrenzte Differenz ist 0,000000001090. Das prüft lokale Kontinuität der Klimaabfrage an dieser Grenze; es beweist keine planetenweite Abwesenheit visueller Rendernähte.

## Nachweise und Sichtprüfung

| Ansicht | Abtrag / Geld | Kandidaten | p95 Framezeit im Review |
|---|---|---|---:|
| [Vorher](before.png) ([Log](before.log)) | 0 m³ / 0 | keine Records, keine Instanzen | 14,608 ms |
| [Nahe Bodenansicht](ground.png) ([Log](ground.log)) | 1.446,628330 m³ / 43.906,288400 | beide `Released`, beide visuell erkennbar | 16,609 ms |
| [Flugansicht](flight.png) ([Log](flight.log)) | 1.446,628330 m³ / 43.906,288400 | exakt dieselben beiden Records/GLBs, Baumkrone am Grubenrand erkennbar | 15,912 ms |

Der Abräumzustand hat sechs reale freigegebene und gespawnte Kandidaten (je drei in Nadelwald/Hochgebirge), verteilt auf vier Gruppen, fünf geladene Assets. Beide verfolgten Instanzen melden in den Boden- und Flugansichten denselben exakten Weltanker (`ground_delta_m=0.000000000`), dieselben IDs, Biome, Modelle und Maßstäbe sowie `visible=true`. Letzteres ist der tatsächliche Render-ECS-Status, keine Behauptung, dass alle Meshes trotz Verdeckung in jedem Screenshot als Pixel sichtbar sind. Im nahen Bild steht der Baum plausibel auf dem freien Boden und der Stein steht daneben; beide haben Kontaktschatten. Im Flugbild verdeckt die Grubenwand den größten Teil der Szene. Vorher findet man keine vorschnell platzierten Pflanzen.

**Konkrete offene Sichtmängel:** Im Nahbild zieht eine scharfe cyanfarbene Linie geradlinig über den trockenen Boden, die Eiswände zeigen gezackte Streifen und oberhalb der Grube sind auffällige Platten/Schlitze. Das Flugbild zeigt die Naht und weitere Oberflächenkanten ebenfalls. Es handelt sich nicht um nachgewiesene Sprünge der Klimaabfrage, sondern um noch zu korrigierende Umgebungsdarstellung (E99). Eine korrigierte Fassung muss dieselbe Mischzone erneut visuell prüfen. Die Flight-Ansicht verifiziert stabile ECS-Identität, aber nicht freie Pixel-Sicht auf beide Pflanzen-/Felskörper. Der mechanische Runner meldet 3/3 erfolgreich, Exit 0, keine Fehler, identisches Kandidatenpaar, unveränderte eingefrorene EXE und Eingabedateien. Die Framezeiten gelten ausschließlich für diese drei lokalen Läufe.

[Original-Manifest mit Hashes und exakten Logzeilen](results.json) (Runner `tools/review_mixed_biome.ps1`). Die drei PNG-Dateien sind unbeschnittene Originale, SHA-256 stimmt mit dem Manifest überein. Alle in dieser Mappe abgelegten Logzeilen sind die tatsächlichen `REVIEW MIX`-/`REVIEW`-Ausgaben, ohne lokale Pfade oder Sitzungscodes. Diese drei Runs sind Solo; keine Behauptung eines Zwei-Client-Mischzonen-Tests. Der Abschluss von E107 erfordert weiterhin die korrigierte Sichtprüfung und den gemeinsamen tatsächlichen Identitätsnachweis für Host/Gast/Wiedereinstieg; kein persönliches Playtest-Urteil erforderlich.
