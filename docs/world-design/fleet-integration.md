# Waldflotte im echten Spiel: Produkt- und Startpfad

Pruefstand `7613b688`, Auftrag WORLD-FLEET-PRODUCT-CORE (31.12.2026).

## Konkreter Fehler: falscher nativer Spielpfad

Die bisher gestartete einfache Compact-Solo-Instanz (`FOREST_FIELDBOOK_COMPACT_SOLO=1`) hat absichtlich keine autoritative Flotte. `NativeBookController::configured` und die Assertions in `forest_planet_global_play.rs` schliessen zugleich Extended aus. `install_fieldbook_session` registriert Fleet nur bei einer passenden Extended-Auswahl; der einfache Compact-Zweig `start_after_cover` erstellt den SessionPlay ohne ExtendedSessionOwner und ohne Fleet-Anbindung. Deshalb stehen im Spiel weder echte Fahrzeugkauf-/Sitzlogik noch deren HUD bereit. Das ist kein fehlendes GLB und kein Geldproblem. Bisherige einfache Compact-Spielstaende haben einen anderen Vertrag: nicht umbenennen, ueberschreiben oder still konvertieren.

### Aktuelle E288-Quelle: der echte Originalstations-Kandidat

Wichtig: Der fruehere **Compact Extended Solo**-Vertrag (`FOREST_FIELDBOOK_COMPACT_EXTENDED_NETWORK=1`, `FOREST_BOOK_COMPACT_EXTENDED_SOLO_SLOT=...`) gilt nur fuer historische Assetwurzeln OHNE E288-`energy_free_players`. Der aktuelle Baum `7613b688` hat `energy_free_players=true`. `NativeBookController::configured` prueft `source_robot_power == robot_power` und verlangt fuer den neuen lokalen Solo die echte Generator-/Tracks-Auswahl. Der alte Vier-Flag-Start bricht sonst bei der Initialisierung ab. Nicht durch Balancing-Downgrade umgehen.

Die aktuelle lokale Kandidatenwahl benoetigt gemeinsame HD-Originalmodelle, aktuelle passende Balancing- und Generator-/Robotermodelle, echten separaten Slot und unveraenderte originale Homebase. Keine alte Compact- oder Netzwerk-Auswahl, keine Sandbox. In einer **frischen** Prozessumgebung (vorhandene alte `FOREST_BOOK_*`, Netzwerk-, Proof-, Sandbox- und konkurrierende Modevariablen nicht erben):

```powershell
$env:FOREST_ASSET_ROOT='<verifizierter aktueller HD-Assetstage>'
$env:FOREST_FIELDBOOK='1'
$env:FOREST_FIELDBOOK_EXTENDED='1'
$env:FOREST_FIELDBOOK_CONFIGURED_HEAT='1'
$env:FOREST_OWNER_TREE_BANK='1'
$env:FOREST_FIELDBOOK_NORMAL_WORLD='1'
$env:FOREST_FIELDBOOK_NORMAL_STATION='1'
$env:FOREST_FIELDBOOK_NORMAL_STATION_COMPACT='1'
$env:FOREST_FIELDBOOK_NORMAL_STATION_INDUSTRY='1'
$env:FOREST_FIELDBOOK_INDUSTRY='1'
$env:FOREST_FIELDBOOK_STORAGE_POWER='1'
$env:FOREST_FIELDBOOK_JETPACK='1'
$env:FOREST_FIELDBOOK_ROBOT_TRACKS='1'
$env:FOREST_FIELDBOOK_GAS_GENERATOR='1'
$env:FOREST_FIELDBOOK_ROBOT_POWER='1'
# Falls aktueller paged Ground-Kandidat gewaehlt wird, die naechsten zwei Zeilen:
$env:FOREST_FIELDBOOK_PAGED_GROUND='1'
$env:FOREST_BOOK_PAGED_SOLO_SLOT='<privater neuer Pfad>.forest-globe-paged-extended-solo-checkpoint'
# Andernfalls beide Paged-Zeilen weglassen und ausschliesslich:
# $env:FOREST_BOOK_COMPACT_ROBOT_POWER_SOLO_SLOT='<privater neuer Pfad>.forest-globe-compact-extended-checkpoint'
& '<gepinntes aktuelles forest_planet_global_play.exe>'
```

Quelle fuer die Anforderungen: `forest_fieldbook_session.rs` 472–590, `forest_planet_global_play.rs` 1929, 2017–2050; `owner_tree_bank.rs` verlangt `nature_profile: owner-hd-candidate`, `tree_source_commit: 0f0f728d541ad001b0a14cc68d0cc58eb628e73f`, 147 exakt gepinnte Bankdateien. Ein existierender HD-Stage `assets-hd-a962d0b5` hat diese Manifestmerkmale und Generator-GLB; daraus wird **kein** aktueller vollstaendiger Root-Beleg ohne Pruefung abgeleitet. Stage-Aktualisierung nur bewusster autorisierter Asset-Prozess, keine neuen dicken Kopien neben laufendem Build.

Native `FOREST_GLOBAL_PROOF` und `FOREST_GLOBAL_GAMEPLAY_PROOF` sind explizit unvereinbar mit Fieldbook; keine gesonderte native Fleet-Kauf-Proofvariable vorhanden. Fuer echte Abnahme daher bewusst den realen Menuepfad mit neuer eigener Rolle/Fresh Solo, G, 1–5, Enter, F und regularem Bewegungseingang betatigen. Nicht auf historische Fleet-Proof-/Sandbox-Routen ausweichen. `WALDFLOTTE Bodenmaterial gezeichnet` beweist nur Material-Gate, nicht Kauf/Bewegung. Historisches `WALDFLOTTE <Tier> lod<...>` betrifft das nicht-HD Art-System; in selektiertem HD sind tatsächliche sichtbare LOD0-Original-Instanz, passende `HdSeatStamp`/Source/Frame/Körperpose, echte Quittung/Wallet und Fahrzeug-Bewegung gesondert nachzuweisen. Das alleinige Fehlen eines Logtextes in HD ist nicht fehlendes Modell.

## Tatsachliche Benutzerkette

1. Im Fieldbook neue lokale **Solo**-Welt erstellen (separater Extended-Slot). `open_extended` setzt `ExtendedSelection.fleet` fuer lokalen Solo und expliziten Host; der gewaehlte Generator-/Paged-Solo-Owner erstellt den echten SessionOwner; historische kompatible Compact Extended nutzen `fresh_compact_solo`. `prepare_for_profile` erstellt die reale leere Garage, `prepared.finish` bindet den exakt gewaehlten Weltvertrag; `attach_prepared` validiert Weltidentitaet, Quellprofil und Rollenberechtigung. Es gibt anfangs absichtlich kein gekauftes oder gespawntes Fahrzeug.
2. Auf trockenem, begehbarem Terrain am Home-Road-Start bleiben. G (oder Gamepad Start) oeffnet Feldservice, Ziffern 1–5/Pfeile waehlen Stufe, Enter kauft und steigt ein (bei Besitz nur einsteigen). Das B-Menue ist Werkzeugladen, kein Fahrzeugkauf. Aktiver Fleet-HUD zeigt Funds/Predecessor/Owned/Buy, Auswahl und realen Stellplatzstatus. `board_pad` prueft kanonische Terrain-/Kollisions-/Road- und Stellplatzdaten innerhalb des bestehenden Servicebereichs; kein freier Spawn durch ein Haus, keinen Kauf ohne passenden Stellplatz. Keine separate Orts- oder Wallet-Erfindung. Feldservice ist auch ohne fertig platzierte bauliche Garage legal; keine irrefuehrende Bezeichnung als registrierte Garage.
3. `Garage::buy_via` validiert die Vorgangerstufe und vorhandenen Besitz. `board` eroeffnet einen realen Kaufauftrag erst nach Stellplatzpruefung. Der native Adapter `Authority::pay_vehicle` benutzt `ExtendedSessionOwner::debit_local_garage` auf dem Bridge-Wallet mit echtem Auftrag/Receipt; Besitz wird erst danach veraendert. Kein erneuter Debit beim Einsteigen in eine bereits gekaufte Stufe. Neuer Slot muss normal erspieltes Guthaben oder separat autorisierte Testmittel verwenden, niemals Sandbox als heimlichen Ersatz.
4. Geraet wird durch `index` und Originalmodell geladen; nur ein bezahltes aktives/parkendes Fahrzeug, nicht fuenf statische Schaustuecke. F steigt nach realem Stopp/Landung aus, F am geparkten Fahrzeug setzt nach pruefbarer Naehe/Support/Kollision wieder ein, sonst oeffnet es den Feldservice. W/A/S/D Bewegung; Flugbetrieb nach vorhandener Cessna-/UFO-Steuerung. Die vier vorhandenen Land-/Luft-/Wasserpfade bleiben mechanisch unterschiedlich; reine Transportstufen bekommen keinen erfundenen Heat-Pass.
5. M (Heizmodus) / linke Maustaste (manuell) fuer die drei Arbeitstypen, sofern Freigabe und vorhandenes Geraet passen. `dispatch_confirmed` verarbeitet nur bestaetigte Owner-Frames, `dispatch_work` akzeptiert kanonische Boden-/Objekt-Receipts bei zur Welt passenden Kontaktzeugen; G-Klasse und Cessna haben `can_heat()==false` nach Balancing. Im Koop ist lokale Flotte nur fuer die tatsaechlich gewaehlte Owner-/Host-Fleet-Capability; Guest erhaelt keine zweite lokale Garage bzw. Wallet und benutzt bestaetigte Repraesentationsdaten getrennt.

| Stufe | Tatsachlicher Preis | Geraet | Model-Root `models/waldflotte/` |
|---|---:|---|---|
| G-Klasse | 3.600 | Transport | `front/gelaendewagen_lod{0,1,2}.glb` |
| Cessna | 8.000 | Transport | `front/buschflugzeug_lod{0,1,2}.glb` |
| Unimog | 24.000 | Dampfglocke | `front/unimog_lod{0,1,2}.glb` |
| Hovercraft | 72.000 | Doppelgeblaese | `front/hovercraft_lod{0,1,2}.glb` |
| UFO | 240.000 | Senkrechter Heizstrahl | `ufo/ufo_lod{0,1,2}.glb` |

Summe aller sequentiellen Anschaffungen = 347.600 EUR nach `assets/balancing.toml`. E288: neue Spielerfahrzeuge haben keine Ladepflicht. Alle Werte bleiben in der originalen Balancing-Datei. LOD-Swap in `fleet/art.rs::present` bindet Original-GLB-Szene anhand der gewaehlten Stufe, loescht alte fremde Rig-Entitaet, behaelt alte LOD bis die naechste bereit ist. HD verwendet separat die verifizierte originale Modellbank. Keine neue Modellgeometrie.

## Nachweise / offene Gates

- 15/15 vorhandene echte GLBs geprueft: `git ls-tree -r HEAD assets/models/waldflotte` gegen `git hash-object` der Files im bestehenden Assets-Stage `assets-632e07bb-perf`; alle 15 Byteidentitaeten stimmen mit `7613b688` ueberein. Kein alter GLB-Stand und kein Proxy fuer diese 15 Pfade.
- 11/11 tatsaechliche Rust-Unit-Tests des **unveraenderten** `src/forest_planet/fleet_profiles.rs` + exakt zugehoeriger `assets/balancing.toml` mit gecachten Bevy/Serde/TOML/Postcard rlibs per `rustc --edition 2024 --test` (kein Cargo, keine GPU) gruen, 0,06 s. Umfang: exakt gebundene Garage-/Preis-/Energieprofile, sequentielle Besitzvalidierung, Groessenraster, E291-Flugprofil, beide Transportstufen ohne Arbeit sowie gemeinsame Heizbudgets.
- Quellcodepfad und Eingabekette inspiziert; noch kein neuer nativer Kauf-/Fahr-/Flug-/Heat-Nachweis. Nicht behaupten, dass alle Stellplaetze dieser konkreten Welt tatsaechlich passierbar seien, bevor die Native-Pruefung stattfindet.
- Zweiter UX-Befund: `fleet/hud.rs` versteckt bei Unified On-Foot die eigene G/F-Anleitung aufgrund `play.legacy || f.driven || f.menu`; Fieldbook nennt das Kaufziel, aber keinen echten Kaufknopf. Pfad im E349-SHOP-UX-Besitz von Doti, separat koordiniert; dieses Paket aendert ihn nicht ohne Uebergabe.
- Naechste native Pruefung mit passender aktueller Generator-/Paged-Originalstations-Instanz: Weltstart, echtes Budget erwerben oder autorisierten Testbetrag verwenden; Garage am Home-Road oeffnen, sequentiell fuenf Stufen kaufen (fuenf Receipt-/Wallet-Deltas), Originalmodelle an sichtbarer Kamera, jeweils fahren/fliegen/schweben, F aus-/einsteigen. Unimog/Hovercraft/UFO auf echte Frostflaechen, Transportstufen ohne Heat. Speichern/Reload auf echtem Slot; Host/Guest nach passendem Zusatzprofil, ohne gefaelschte Besitzkonten. Erst danach vollstaendige Abnahme.
