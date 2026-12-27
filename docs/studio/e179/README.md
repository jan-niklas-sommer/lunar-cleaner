# E179 · Gerichtete Funken und lokales Metallglühen

## Nutzung und Übergabe

Reiner lokaler Darstellungsadapter in `src/studio/heat_fx/`, off per Default; kein eigenes Treffer-, Schmelz-, Werkzeug-, Gerätezustands-, Wetter-, Netzwerk- oder Save-System. E191 integriert. E154 bleibt Eigentümer der Basismaterialien, E177/E178 anderer Effektfamilien, E180 des Audiopfades. E119 besitzt den allgemeinen Gameplay-Pool; am Ausgangsstand existiert dessen src/fx/pool.rs noch nicht. E53 besitzt bereits eigene gepoolte Feuerstock-Funken in src/fx/tools.rs.

```rust
use studio::heat_fx::{StudioHeatPlugin, HeatPresentation, HeatFxSet, HeatFxState};
// Einmal nach den DefaultPlugins:
app.add_plugins(StudioHeatPlugin);
// Der produktive Adapter liefert zuerst HeatPresentation:
// mode Off/Reduced/Full, reduce_flashes, epoch, visual_dt_s,
// render_origin (DVec3), camera_absolute (DVec3), camera_right_world,
// render_layers des tatsächlichen Welt-/Handkamera-Adapters,
// höchstens 16 priorisierte HeatSource-Instanzen.
// System-Reihenfolge: Adapter.before(HeatFxSet::Advance)
// E154-Publisher nach HeatFxSet::Advance, vor TransformSystems::Propagate:
// let fresh = wear_state.packed_for(binding.flags);
// tag.value = heat_fx.extend_e154_tag(owner, fresh, binding.flags);
```

- Ein HeatOwner ist eine logische Quelle plus **neue Gerätegeneration** bei jedem Mount/Wechsel. epoch wechselt beim neuen Spiel/Snapshot-Reset. Die aktive Quellenliste enthält nur noch vorhandene, bestätigte Besitzer. Quellenwechsel/Entfernung räumt die alten Partikel und lokalen E179-Glühwerte im gleichen Frame weg.
- Der Adapter übergibt serial_floor als bereits bestätigten/konsumierten Kontaktstand bei Anmeldung oder Wiederanmeldung. Nur echte, monotone Kontaktereignisse oberhalb dieser Grenze werden einmal verarbeitet. Kein Abspielen alter Treffer beim Laden eines Snapshots. Auch OFF und reduzierte Modi konsumieren die neuesten Serien, ohne Partikel später nachzuholen. Außerhalb der 16 priorisierten Slots muss der Adapter seinen bestätigten Serial-Floor weiterführen; kein unbeschränkt wachsendes History-Wörterbuch.
- HeatSource.load ist die bereits bestätigte Nutzung 0..1, cooling die gelieferte Kühlstärke 0..1, metal_anchor eine ausdrücklich bekannte Metallfläche mit Außennormale (kein geratenes beliebiges Steel-Material). ConfirmedContact ist ein tatsächlicher Kontakt mit absolutem DVec3-Punkt, radialem Up, gewünschter Auswurfrichtung, Material und optional bekannter zweiter Bodenebene.
- SparkOwner::Existing ist Default. Nur **explizites exklusives** SparkOwner::StudioHeat und ContactMaterial::Metal erzeugen E179-Sparks. E53/E119 dürfen denselben Kontakt dann nicht parallel visualisieren. Eis/Stein/unbekannt erzeugen bei E179 keine Metallfunken. Es entstehen niemals Treffer, Kollisionen oder Änderungen der Abtragsberechnung durch Partikel, Licht, verworfene Budgetanfragen oder OFF.
- Die E154-Brücke setzt ausschließlich den vorhandenen HOT-Byte auf max(frisches Baseline-HOT, lokale E179-Impulse), wenn die tatsächlichen E154-Flags HOT erlauben. Frost, Soot, Wet, Klassenparameter, UVs und Originalmaterialien bleiben unverändert. Kein Material pro Entity oder dynamische Material-Cache-Vermehrung. Wichtig: immer **frisch** gepackten Baseline-Tag liefern, niemals den vorherig ergänzten Tag als Ausgangswert nehmen. Beim Gerätewechsel setzt E154 selbst seinen Baseline-Besitzer zurück; E179 kann keine absichtlich noch aktive E154-Basis löschen.
- Off liefert exakt die frische Baseline zurück, versteckt das einzige Spark-Mesh und setzt die vier eigenen Lichtleistungen auf 0. Reduced bzw. reduce_flashes lässt nur ruhige begrenzte ergänzende Metallwärme bis 0,55 übrig: keine E179-Partikel oder dynamischen Lichter. Dadurch werden keine fremden E154-/E177-Glühregeln versprochen/überschrieben.
- Die Art-Zeitkonstanten (Aufheizen, Ausklingen) sind ausschließlich kosmetisch, keine Änderung von balancing.toml. Kein eigener Spielclock: die bestätigten externen Render-Delta-Sekunden sind auf 0,2 begrenzt. Die Oberfläche bleibt optisch unter Last warm und kühlt monoton bis **exakt Null** ab. Restpartikel sterben nach kurzer Flugphase oder vor Eingang in die gelieferte Kontakt-/Bodenebene.
- Absolute DVec3-Flugpunkte bleiben bei Floating-Origin-Wechsel ortsfest; erst beim Bau des einen nativen Meshes in den aktuellen Renderraum umgerechnet. Das Band verwendet tatsächlichen Kamerawinkel, vorherige Flugposition, Tiefentest und einen eigenen weichen HDR-Taper-Shader. Keine Bildschirm-Overlay-Streifen, keine Hunderte neuer Entities; keine gegenüberliegenden Doppelquads.
- Maximal 16 aktive Quellen, 24 lebende Funken pro Quelle, 256 insgesamt, 5 pro neuem kontaktbestätigtem Ereignis. Ein einziger wiederverwendeter Mesh-/Materialhandle, eine fortlaufend gebaute begrenzte Vertex-/Indexliste, vier fest angelegte kontaktnahe Lichter. E179 emittiert keine Spielobjekte. Bei Budgetüberschreitung werden rein optische Funken verworfen, ohne Nachholen. Die optionalen E119-Adapter dürfen dieselbe Kapazität übergeben, aber nicht zusätzlich einen zweiten Renderpfad starten.
- Maximal vier schattenlose, warmfarbige Lichter, 0,85 m Reichweite, maximal 135 lm, glatt aus dem Wärmelevel abgeleitet. Nur für explizit offen exponierte Kontaktanker in Kameranähe. Kein globaler Lichtzugriff; Einstellungen und vorhandene Licht-/Kamera-Entitäten werden nicht verändert. Bei verdeckten Kontaktstellen open_light=false, da schattenlose Lichter durch Wände streuen könnten. Für Produktionskamera-Wahl/Schichtung und etwaige separate Ego-/Weltperspektiven gibt es eine explizite RenderLayers-Übergabe; ein Ribbon-Mesh ist zur ausgewählten lokalen Kamera ausgerichtet. Für mehrere gleichzeitige unabhängige Kameras braucht der Kernadapter separate View-Instanzen, keine automatische globale Duplizierung.

## Native Probe

Die Bevy-native eigenständige Szene verwendet direkt 16 unveränderte originale `models/early/bunsenbrenner.glb` (E42) samt echten E154-HOT-Materialklassen HeatGlyphTrim und RetainingFerrule, ohne Ersatzmesh. Dazu vorhandene fünf Supply-/Helper-/Basalt-GLBs und einen separaten stilisierten Prüfstand mit echter gebohrter Metallaufnahme, 0,6 mm radialem Spiel und kleiner warmer innerer Metallprobe, Bodenebene und E169-Himmel. Die zusätzliche Prüfcoupon-Oberfläche nutzt den **originalen** E154-WearMaterial-Shader und -Maskentextur. Ihre spezielle HOT_UP-Klasse ist ausschließlich Teil dieses Prüfstells, kein neues generisches Produktionsmaterial. E154 arbeitet mit eigener aktiver Basis weiter; E179 ergänzt nur die entsprechende lokal berechnete Wärme.

Der exogene Kontaktfeed ist **geskriptet**, nicht tatsächlich spielmechanischer Abtrag: sichtbare Kontaktposition, 12 Metallkontakte/s, Aufheizen, Auswurf, kurze gravitationsbedingte Flugbahn, Abkühlung, dieselben realen Modelle bei OFF/ON und Gerätewechsel. Die Ice/Existing-Felder sind bewusste semantische Filterproben bei identischer Prüfgeometrie, kein behauptetes echtes Eis-Treffer-Spielverhalten. Bench ABBA mit allen 16 aktiven Quellen bei gleichem Feed und identischer Weitkamera; E172s echter RenderGraph-GPU-Timer wird direkt wiederverwendet, keine GPU-Zeit aus Wallclock erfunden. Keine auditive Neuentwicklung; kein synthetischer Sound oder Musik.

```powershell
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_INCREMENTAL='0'
cargo test --locked --offline --example studio_e179 -j4
cargo build --locked --offline --example studio_e179 -j4
$env:WGPU_BACKEND='vulkan'
cargo run --locked --offline --example studio_e179 -- C:/<new-absolute-proof-folder>
python tools/studio/e179/review.py --raw C:/<proof-folder> --archive C:/<new-archive-folder> --ffmpeg C:/<ffmpeg.exe>
```

## Herkunft

Originaler E179-Shader und analytische Partikelgestaltung; keine Downloads oder fremden Musik-/Bilddateien. Bevy 0.20.1 (MIT/Apache-2.0) und bestehender E172-Timestamp-Pfad. Wiederverwendete Repo-Assets mit Originalherkunft in assets/models/early/README.md, assets/models/supply/README.md, assets/models/bots/README.md, E154-Wear-Masken und E169-Sky. Terrain-Originalherkunft in assets/models/terrain/README.md. Keine Übernahme von E226-Referenzbildern; nur freundliche warm-kalte Lichtführung und klare stilisierte Konturen.


## Native Abnahme R2 (27.12.2026)

- Feature-Basis `bcad8a7`, gepinnte Bevy 0.20.1. Unveränderliche native R2-Binary SHA-256 `572475f0854ff3b1bdd336c23038c11ded9e9b49ddf779848770b65a547a3e9c`. **19/19 Tests grün**, einschließlich sieben eigener Wärme-/Partikel-/Serial-/Budgettests sowie der importierten E154/E169/E172-Regressionstests. Native Build 12,55 s im gemeinsamen Dev-Cache. [Test](proof-r2/test-r2.log.gz) · [Build](proof-r2/build-r2.log.gz) · [vollständiges natives Log](proof-r2/native-r2.log.gz).
- 83/83 native 1280×720-Aufnahmen, 21/21 geladene und abhängigkeit-vollständige echte GLB-Instanzen, 32/32 originale E154-HOT-Bindungen an den 16 Werkzeugen, keine verworfene/blanke Aufnahme. Zusätzlich 16 echte Geometrie-Prüfcoupons mit separat semantischem E154-WearMaterial.
- R1 hatte bereits korrekte Zustände, war aber visuell zu dunkel und zeigte deutlich zu dicke Funken. R2: **gleiche Kamera und Phase**, helleres warm-kaltes Licht, bestehender E69-Bloom-Wert 0,14 für die Vorschaukamera, reale Umfeldmodelle, kleinere warme Metallprobe innerhalb einer wirklich gebohrten, angefasten Aufnahme, gerichtete feinere HDR-Glutspuren. Keine Verdoppelung des Metallmeshes.
- Die unabhängige GLB-Vertexprüfung hat den echten GripShell-Unterpunkt y=1,01682659 m bei z=0,15163855 m ermittelt; Gummiauflage endet bei 1,0169 m, elastischer Sitz 0,073 mm. Keine schwebende Requisite und kein Griff durch den Sockel. Originaler Nozzle-Anker (0, 0,99633523, −0,07383028) m führt zum sichtbaren Kontaktpunkt (0, 0,885, −0,18637405) m auf dem eingesetzten Metallplug. 0,6 mm radialer Spalt zwischen heißem Plug und realem Bohrungsprofil. [Unabhängige Messung, GLB-Hash, A/B-Analyse](proof-r2/qa.json).
- [R1 kalt](proof-r2/before-r1-cold-off.jpg) → [R2 kalt](proof-r2/cold-off.png), [R1 unter Last](proof-r2/before-r1-motion-009.jpg) → [R2 unter Last](proof-r2/motion-009.jpg). [72 native Bevy-Zeitpunkte als 3,0-s-24fps-Bewegungsprobe](proof-r2/native-contact-motion.mp4) (Originalframes, keine Interpolation, vollständig decodiert). [Kontakt im Flug](proof-r2/motion-018.jpg) · [Release](proof-r2/motion-045.jpg) · [Abkühlung](proof-r2/motion-071.jpg).
- Kalt/OFF, kalt/ON, Gerätewechsel und final OFF sind jeweils **pixelgenau identisch**, RGB Max=0, MAE=0. Beim Gerätewechsel: 0 Partikel, 0 Licht, 0 E179-Heat und 0 HOT-Byte der neu initialisierten E154-Basis. [Switch](proof-r2/switched-cold.png) · [final OFF](proof-r2/off-final.png). Auch Foreign-Pool/Ice-Semantik: keine E179-Sparks; [Reduced](proof-r2/reduced.jpg) und [Reduce Flashes](proof-r2/reduced-flash.jpg): 0 Partikel, 0 lokale Lichter, E179-Heat ≤0,55. Das unabhängige E154-Basisglühen bleibt dort bewusst erhalten. Bei normalem Release erreichte die zusätzliche E179-Wärme exakt 0 innerhalb der 1,5-s-Abkühlphase, während die ursprüngliche E154-Langsamkühlung noch bewusst sichtbar ist (E154 besitzt deren Zeitkonstante). Ein neues Gerät ist hingegen sofort ganz kalt.
- [Weitkamera unter Last / Full](proof-r2/wide-on.png) und [dieselbe echte E154-Basis / OFF](proof-r2/wide-off.png), Null-Delta beim Umschalten. Unverändertes HOT-Byte 255, Full erzeugt sichtbar die lokal begrenzten Funken/Licht; RGB maximale Differenz 155/255, 23.269 geänderte Pixel, 3.166 Pixel mit Differenz >2, 357 Pixel >12, Gesamtbild-MAE nur 0,02494. Die geringe Gesamtbildänderung ist **erwünscht**: keine globale Aufhellung oder breite künstliche Flash-Animation. Die Nahaufnahmen zeigen den sichtbaren Effekt, die Weitansicht ist die feste Belastungskamera.

### Nativer Dauerlastvergleich (16 gleichzeitig geladene Quellen)

RTX 5080, Vulkan, NVIDIA 617.14, Windows 11 / Ryzen 7 9800X3D / 61,6 GiB; gleicher Bevy-Build, gleiche Weitkamera, identische Geometrie, E154-Basis, Bloom und E169-Sky. 120+ Warmup-Frames nach vollständigem Asset-Load je Block; danach **600 unterschiedliche native E172-WGPU-RenderGraph-Zeitstempel pro Block** (2.400 insgesamt, keine Readback-/Screenshot-Zeit im Messfenster). Extern vorgegebene 1/60-s-Visual-Deltas, 30 neue Kontakte/s je Quelle, rein kosmetische Last. Die eingespielten Kontaktdaten sind identisch; beim Wechsel der Geräteserie wird der optische Zustand sauber zurückgesetzt.

| ABBA-Block | GPU P50 ms | GPU P95 ms | Real-Intervall P50 ms | Peak Partikel / Quads / Licht | In Messphase verworfene rein optische Funken |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 OFF | 0,438784 | 0,513024 | 2,4770 | 0 / 0 / 0 | 0 |
| 2 Full | 0,450304 | 0,550912 | 2,3919 | 256 / 250 / 4 | 16.683 |
| 3 Full replay | 0,447232 | 0,472832 | 2,4077 | 256 / 250 / 4 | 16.760 |
| 4 OFF | 0,414464 | 0,433152 | 2,4445 | 0 / 0 / 0 | 0 |

Direkt benachbarte GPU-P50-Mehrzeit +0,01152 ms und +0,032768 ms. Begrenzung bleibt unter forcierter Dauerlast aktiv; keine unbeschränkt wachsende Entity-/Material-/Partikelzahl. Rohwerte pro unterschiedlichem Diagnostic-Zeitstempel in [OFF](proof-r2/perf-1-Off.csv), [Full](proof-r2/perf-2-Full.csv), [Full replay](proof-r2/perf-3-Full.csv), [OFF replay](proof-r2/perf-4-Off.csv). Nearest-Rank-P50/P95 unabhängig nachgerechnet, Partikel-/Quad-/Lichtspitzen aus den CSVs bestätigt. Zeitgleich laufende unabhängige CPU-Arbeiten wurden nicht angehalten, deshalb die gekoppelte Real-Intervall-Messung nur Kontext, **keine isolierte CPU-Verbesserungsbehauptung**. E172 misst die echte GPU-Rendergraph-Spanne und nicht Present/gesamte CPU-Bildzeit. Vorhandene externe Vulkan-EOS-Overlay-Manifestwarnung und Headless-ShadowLodOrigin-Hinweis (eigene Kontaktlichter schattenlos) im Log; keine projektbezogenen fehlenden Assets/Shaderfehler.

[Archiv- und Quellhashes](proof-r2/MANIFEST.json): Native Roh-PNG-SHAs aller 83 Dateien in qa.json, ausgewählte exakte PNG-Abnahmen archiviert, kompakte JPG-Schlüsselphasen und kurzer nativer Clip. Keine großen Rohvideos ins Repo. Die Prüfstandskonstruktion ist nur in der eigenen Studio-Vorschau, keine Änderung an tatsächlichen Spielmodellen oder Materialklassen. E190/E191 müssen die echte E154-Adapterreihenfolge, E53/E119-exklusive Ereignishoheit, Ego-/Partnerkameras und Kontaktübergaben im gesamten Spiel prüfen. E179 verändert weder Trefferbild noch physische Treffermenge; dies ist eine reine visuelle, budgetverwaltete Präsentation, keine behauptete Live-Gameplay-/Koop-Abnahme.
