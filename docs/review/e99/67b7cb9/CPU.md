# E99: geschlossene Graben-Geometrie, technische Nachprüfung

**Buildstand:** `67b7cb9` (integrierte Bevy-0.20.1-Revision), 27.12.2026. **Status:** CPU-Nachprüfung bestanden; native Sichtprüfung, Film und abschließender A/B-Performancevergleich stehen noch aus. Ticket E99 bleibt offen.

## Reproduzierter Fehler

Die [native Vorprobe ad88767](../ad88767/README.md) zeigte in Rich wie Cheap identische großflächige Sterne zwischen der Eisoberfläche und dem Grabenboden. Die geometrische Diagnose `520afba` reproduzierte dies mit dem tatsächlichen Seed-42-Abtrag: ein vom Kraterinneren auf die Rückwand gerichteter Strahl (Azimut 4/12, 52 % der Säulenhöhe) traf laut autoritativer radialer Abfrage nach 5,963 m. Es gab jedoch keinen sichtbaren Frontflächen-Treffer; die zweiseitige, rein diagnostische Abfrage traf dasselbe grobe Feldmesh 642 bereits nach 5,872453 m. Betroffene Kachel: x=9, y=-5, verändert, nicht fein besessen. Die wirkliche Nachbarschaft wechselte von 6492 mm Resttiefe auf 0 mm. Damit war falsche Flächenausrichtung nachgewiesen; keine bloße Shader- oder Transparenzstörung.

## Korrektur

- `23508a8` / integriert `bc72243`: nicht fein dargestellte veränderte Kacheln verwenden 0,2/0,4-m-Repräsentantsäulen mit tatsächlichen Schichtwänden; gemeinsame Eltern-/Feldkanten, 6,4-m-Gruppenkanten und kreuzende Übergangsprofile werden geometrisch verbunden. Feinbudget bleibt 64 Patches und priorisiert tatsächliche Schnittkanten gegenüber vollständig abgetragenem Innenraum.
- `9ab3168`: der Test prüft auch tatsächlich vorhandene Hintergrundmeshs benachbarter Felder; die physische Treffer-Hex-ID muss im Mesh-Satz enthalten sein. Eine zweiseitige Trefferabfrage dient ausschließlich einer Fehlerdiagnose, nicht der Abnahme.
- `d8ecf0d` / integriert `67b7cb9`: die Windung von Deckdreiecken folgt ihrer radialen Projektion, nicht einer eventuell entgegengesetzt geneigten Beleuchtungsnormalen. Grobe Schichtwände orientieren sich explizit zur tatsächlichen niedrigeren Nachbarsäule. Keine zweite Eisoberfläche, keine künstliche Abdeckung und kein Abschalten von Backface-Culling.

## Tatsächlich ausgeführte Nachprüfung

Der bereits kompilierte Test-Harness des integrierten Builds wurde direkt gestartet (keine neue Kompilierung, keine GPU-Aufnahme): `eisplanet-7dbab88d13e773d7.exe --exact <Testname> --nocapture`. Vorherige integrierte Gesamtsuite: 317 bestanden, 0 fehlgeschlagen, 8 ignoriert.

| Testname (unter `planet::volume_view::tests`) | Ergebnis | Dauer des Test-Harness |
|---|---|---:|
| `real_seed42_crater_rays_meet_opaque_mixed_lod_walls` | Bestanden | 0,81 s |
| `steep_top_taper_winding_is_radial_not_tilted_bed_normal` | Bestanden | 0,01 s |
| `coarse_parent_chords_and_crossing_stitches_are_closed` | Bestanden | 0,01 s |

Der reale E105-Teststand nutzt dieselbe tatsächliche Geometrie, denselben Seed 42 und dieselben thermischen Angebote wie die Vorprobe (Plasma, beschleunigter separater Review, keine normale Spielzeit): 668,605411 m³ entnommen, 65 veränderte Patches, 64 fein gerendert, davon 47 verändert; 750 Schichtwand-Dreiecke im groben Feldmesh. Die 51 Strahlen aus Kraterinnerem und Randperspektive treffen nun tatsächlich sichtbare, frontseitige f32-Meshdreiecke. Größte Entfernung zwischen dem beobachteten ersten Mesh-Treffer und der autoritativen radialen Trefferabfrage: **0,7801 m** (gemischte LOD-Geometrie, Prüfgrenze 1,5 m). Dies ist keine behauptete Zentimetergenauigkeit der groben Darstellung und kein Beweis aller möglichen Strahlen der Welt. Die exakten Patches behalten ihr 2,5-cm-Raster. Der Wert ist ausdrücklich kein GPU-Frame-Timing.

Kompakte originäre Testausgabe:

```text
E99 real seed42 crater rays=51 max_hit_delta_m=0.7801 volume_m3=668.605411 changed=65 owned=64 exact_changed=47 coarse_wall_tris=750
test planet::volume_view::tests::real_seed42_crater_rays_meet_opaque_mixed_lod_walls ... ok
test planet::volume_view::tests::steep_top_taper_winding_is_radial_not_tilted_bed_normal ... ok
test planet::volume_view::tests::coarse_parent_chords_and_crossing_stitches_are_closed ... ok
```

**Nächster Pflichtschritt:** echte neue native Graben-Rand-, Scanner-, Atemloch- und Flugaufnahmen bei gleichem Seed, Vergleich Rich/Cheap (720p und Ultrawide) und Sichtprüfung von Nähten, Schichtwandfarben, Streifen/Flimmern, tatsächlichen freigelegten Pflanzen, Übergängen und Kosten. Der CPU-Nachweis ersetzt keine der visuellen Kriterien.
