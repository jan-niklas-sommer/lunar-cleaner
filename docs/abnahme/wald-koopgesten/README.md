# Feldpost auf dem Waldplaneten

**Prüfstand vom 30. Dezember 2026** · [Übergabe und Dateigrenzen](../../koordination/wald-koopgesten.md)

[13 Sekunden Animation im Originalrig](gesten.mp4) · [Nahansicht des Kontakts](handschuhe.png) · [Hilfeping auf Deutsch](hilfeping-de.png) · [Gemeinsamer Fund auf Englisch](fund-en.png) · [Drei Ping-Töne](pings.wav)

## Im Spiel

Beide Personen treten derselben erweiterten Feldbuchrunde bei. Auf trockenem Boden zu Fuß mit **Atem** lässt sich die Hand frei bewegen. In der kleinen Papierlasche steht die verfügbare Bedienung. Bei anderer Tastenbelegung weicht sie auf freie Tasten aus. Die Kamera, die Laufrichtung und der Mauszeiger bleiben bei der normalen Steuerung.

| Aktion | Tastatur | Maus | Standard-Pad |
| --- | --- | --- | --- |
| Auswahl öffnen | P | mittlere Taste | Steuerkreuz unten |
| Blättern | ← oder → | Rad | Steuerkreuz links oder unten |
| Senden oder einladen | P oder Enter | mittlere Taste | Y |
| Sichtbare Einladung annehmen oder Ping quittieren | Enter | mittlere Taste | Y |
| Ablehnen, zurück oder abbrechen | X | rechte Taste | B |

1. **Winken.** Zweimal P sendet in der normalen Ausgangslage einen kurzen Gruß. Beim Gehen oder Anheben eines Werkzeugs übernehmen sofort wieder die normalen Bewegungen.
2. **High Five.** Einander zuwenden und so nah herangehen, dass die Handschuhe sich erreichen. Auf ebenem Boden sind ungefähr 0,87 m ein guter Ausgangspunkt. Erscheint „Schaut euch an“, die andere Person wieder mittig ins Bild nehmen. P, →, P lädt ein. Erst wenn die Einladung sichtbar ist, kann die andere Person annehmen. Der Host hebt rechts, der Gast links. Die beiden grauen Lederflächen treffen sich vor den Figuren. Das gilt auch, wenn der Gast einlädt. Beide Füße und beide Kameras bleiben frei.
3. **Jubeln.** Für beide ausgestreckten Arme einen Schritt zurücktreten. Der gemeinsame Jubel ist auch ohne Anlass wählbar. Ein markierter, anschließend wirklich aufgetauter Bodenpunkt oder bestätigte Fortschritte in der Siedlung geben einen Vorschlag. Das restaurierte Dorf hat eine eigene Dachgeste.
4. **Zeigen.** „Hier treffen“ markiert den eigenen Stand. „Hier auftauen“ braucht einen tatsächlich verschneiten Treffer. „Fund zeigen“ nutzt den ersten sichtbaren Treffer. Bei freier Hand weist die Figur dorthin. Ein Werkzeug darf für den Ping in der Hand bleiben. Karte und Feldpost zeigen Richtung und Ziel. Der Wimpel gehört dem Partner, die Raute bleibt lokal.
5. **Gemeinsam staunen.** Wer „Gesehen“ zu einem Fund sagt, bestätigt nur den Hinweis. Erst eine gesonderte Einladung samt Zustimmung startet das Staunen. Es gibt keine automatische Bergung, Belohnung oder Kamerafahrt. „Später“ hält die Gelegenheit bis zum Ablauf in der Auswahl bereit.

Standardwerte in [balancing.toml](../../../assets/balancing.toml) unter `[waldgesten]` und `bewegung.interaktion_m`. Der Host legt Dauer und Reichweite fest. Bei falschem Abstand, fehlender Ausrichtung oder belegten Händen hilft die Auswahl beim Aufstellen. Der Host prüft zusätzlich die Sichtlinie und beide Körper bei Angebot und Zustimmung. Schiebt sich nach dem Ja ein Hindernis dazwischen, endet die Geste ohne Positionswechsel.

## Szenen und Nachweise

Die Zielszene für die neue Geste besteht aus einer stehenden Host- und Gastfigur vor der Homebase. Im selben Blick sollen Einladung, bewusste Antwort, Handschuhkontakt und Freigabe erkennbar sein. Der bestehende Feldbuch-HUD und die originalen Winterhandschuhe sind die gestalterische Referenz.

| Ruhe | Einladung |
| --- | --- |
| ![Bestätigte Gastfigur und Lasche](00-rest.png) | ![Einladung des Gasts mit Ja und Nein](01-invite.png) |
| **Kontakt** | **Nach Abbruch mit X** |
| ![Beide Originalhandschuhe im Kontaktfenster](02-contact.png) | ![Normale Schulterstellung und freie Sicht](03-withdraw.png) |

Die vier Bilder stammen aus `connected_high_five_through_original_presenters`. Zwei lokale Endpunkte kommunizieren über die echte Verbindung. Der Host zeichnet Feldbuch und originale Spieler- und Handmodelle aus der bestätigten Kamera. Der Gast läuft als CPU-Endpunkt. Die Testszene nutzt gestreamtes Terrain von Seed 42 mit vereinfachtem Schneematerial und ohne Dekor. Testeingaben und Startabstand sind vorgegeben. Geprüft werden auch die Bewegung der linken und die Ruhe der rechten Gastschulter, beide geladenen Hände und die einmalige Kontaktrückmeldung.

Der stumme Clip zeigt Winken, Zeigen, High Five von außen und aus der Ich-Perspektive, Jubel, Dorffest und Staunen. Er verwendet die produktiven Bewegungskurven und GLBs in einer separaten Prüfkulisse mit 4 cm Höhenversatz über 87 cm beim Abklatschen. Die Zeitwerte kommen aus der TOML. Zum Vergleich nach der Freigabe liefern `00-rest.png` und `11-clear.png` **dieser Rig-Prüfung** denselben SHA-256-Wert `35d01f87b324aebf8c0b56c6a11c507db5cd4cb6eac4ec041465c926b3b40933`. In einem früheren Durchlauf wich nach dem Absenken ein Pixel am Schal ab. Der Hash dokumentiert den aktuellen Lauf auf diesem Gerät. Die beiden HUD-Einzelbilder zeigen gezielt vorgegebene Karteninhalte mit der echten Lunex-Darstellung und den Originalschriften.

**Kontakt am Originalmodell.** [Die Seitenansicht](handschuhe.png) zeigt die beiden grauen Lederflächen beim Abklatschen. Die farbigen Stoffrücken zeigen jeweils zur eigenen Figur. Der Test `only_real_palm_leather_reaches_the_plane_and_cancel_restores_every_joint` liest aus den GLBs beide Figuren in drei Detailstufen und die vier einzelnen Ego-Handschuhe. Er wendet die produktive Pose und die originalen Gelenkgewichte auf die Modellpunkte an. Bei allen 16 Kombinationen erreicht ausschließlich `HandLeder` die gemeinsame Ebene auf 0,1 mm genau. Alle übrigen geprüften Handschuhteile einschließlich des Pelzes am Ego-Ärmel bleiben mindestens 4 mm davor. Nach dem Rücksetzen vergleicht der Test die Gelenke mit ihren ursprünglichen Transformationen.

**Ausholen und Absenken.** Eine erste Zeitlupenprüfung zeigte, dass sich die Handschuhe bereits auf Hüfthöhe kreuzten. Die Figuren winkeln die Ellenbogen beim Heben und Senken jetzt nach außen an. Derselbe Test prüft die tatsächliche Bewegung der Figuren und Ego-Handschuhe bei 6, 9, 12, 15 und 18 Prozent der Dauer und an den fünf spiegelbildlichen Zeitpunkten am Ende. Der zusätzliche Test `short_oblique_wind_up_keeps_both_first_person_sleeves_clear` prüft die Ego-Ärmel an acht Zeitpunkten beim Anheben und Zurückziehen. Die Figuren stehen dabei 82 cm auseinander, um 5 cm in der Höhe und um 12 bzw. −18 Grad in der Ausrichtung versetzt.

**Sichtprüfung.** Die Hand hebt sich beim Winken vor der Kapuze ab. Beim Abklatschen bleiben die Brille und ein Teil der anderen Hand sichtbar. `18-guest-five.png` zeigt die Gastperspektive in der separaten Rig-Prüfung. `19-oblique-five.png` zeigt einen schrägen Kontakt mit 9 cm Höhenunterschied bei 82 cm horizontalem Abstand. Die Papierkarte ist in den geprüften Auflösungen lesbar und die Zielgrafik lässt das Fadenkreuz frei. Spielgefühl und Hörurteil im echten Umgebungsmix sind gesondert zu prüfen. Playtest-Feedback ausstehend.

**Hörprobe.** In [pings.wav](pings.wav) folgen Treffpunkt, Hilfe und Fund im Abstand von jeweils 900 ms. Das sind die [drei originalen Menügeräusche](../../../assets/audio/menu/CREDITS.md) `back`, `focus` und `activate` mit den linearen Faktoren 0,56, 0,44 und 0,68 aus `SessionMenuAudio`. Der mittlere Anschlag klingt kürzer und leiser, der letzte rastet hörbar ein. Die Datei ist ein separater Vergleich ohne Umgebung, keine neue Spielquelle. Die Tests laden die tatsächlichen PCM-Dateien und prüfen auch Stummschaltung und Deduplizierung.

## Zum Nachspielen

Die Entwicklungsrunde verwendet [Compact Extended mit Feldbuch](../E249-native-compact-extended.md) auf dem festen Waldplaneten. Sie startet zu Fuß mit V10, V11 und V13. Für diese Kombination bleiben Solo-Slot, Flotte, Industrie, Roboterstrom, die HD-Baumbank sowie die eigenen V8- und V9-Werkzeugoptionen ausgeschaltet. Auf beiden Rechnern denselben Branchstand verwenden. Die Spielwerte und Originalassets kommen direkt aus dem gewählten Commit.

### Mit dem vorbereiteten Windows-Ordner

In PowerShell im Ordner mit `forest_planet_global_play.exe`, `runtime-assets` und [Spielen.ps1](Spielen.ps1) je eine Rolle starten. Das Skript setzt die Profilwahl nur im Spielprozess. Für jede Host-Probe legt es einen frischen Ordner im eigenen Benutzerprofil an. Der Gast bekommt keinen Speicherplatz. Die Standardverbindung ist lokal.

~~~powershell
.\Spielen.ps1 -Rolle Host
~~~

In einem zweiten Fenster oder auf dem anderen Rechner starten.

~~~powershell
.\Spielen.ps1 -Rolle Gast
~~~

Für **zwei Rechner im eigenen vertrauenswürdigen LAN** beide Aufrufe um `-Lan` erweitern. Nur der Host ergänzt `-HostIPv4` mit der eigenen privaten IPv4-Adresse. Der vorhandene LAN-Transport verwendet [unverschlüsselte WebSockets](../../../src/forest_planet/preview_coop.rs). Die Einladung deshalb privat halten und ausschließlich im vertrauten lokalen Netz spielen.

Für einen Spieltest auf einem einzelnen Rechner beachten, dass immer nur das fokussierte Fenster die Geste steuert. Bei Fokusverlust endet ein Angebot oder eine Bewegung. Für eine gemeinsame Geste mit zwei gleichzeitig aktiven Fenstern dienen auf einem Rechner die automatisierten Proben unten.

1. Am Host **Runde hosten** wählen, Port 0 für automatische Wahl lassen und **Runde öffnen** drücken. Erst dann entsteht die Einladungsdatei am ausgegebenen Pfad.
2. Nur die private Einladungsdatei an den Gast geben. Der Gast legt sie innerhalb seines eigenen Benutzerprofils ab. In **Beitreten** den vollständigen lokalen Dateipfad eintragen und bestätigen. Inhalt und Speicherplatz aus Logs, Git und Aufnahmen heraushalten.
3. Nach dem Beitritt ins Spielfenster klicken, ein paar Schritte auseinandergehen und einander ansehen. An beiden Fenstern muss die kleine Lasche **Gesten & Pings** verfügbar sein. Mit P, P winken. Für den Handkontakt erst auf die passende Entfernung herangehen. Bei einem Wiedereinstieg in die laufende Runde in der Nähe des Startorts bleiben.

### Windows-Ordner selbst erzeugen

Im Repository auf dem Feature-Branch eine frische PowerShell öffnen. Diese Befehle verwenden das normale Bevy-Beispiel und das vorhandene Staging. Ein neuer Ordner pro Lauf hält die Daten getrennt. Das Ergebnis ist ein lokaler Entwicklungsbuild. Für den Bevy-Build bei Bedarf vorab `CARGO_TARGET_DIR` und das temporäre Verzeichnis auf ein Laufwerk mit ausreichend freiem Speicher legen.

~~~powershell
$probe = Join-Path $HOME ('Waldprobe-' + [guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $probe | Out-Null
$assets = Join-Path $probe 'runtime-assets'
$rev = git rev-parse HEAD
if ($LASTEXITCODE -ne 0) { throw 'Commit fehlt' }
python -B tools/forest_preview_assets.py --rev $rev --out $assets --fieldbook --weather
if ($LASTEXITCODE -ne 0) { throw 'Assetpaket konnte nicht erstellt werden' }
python -B tools/forest_preview_assets.py --rev $rev --out $assets --fieldbook --weather --verify-only
if ($LASTEXITCODE -ne 0) { throw 'Assetprüfung fehlgeschlagen' }
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_INCREMENTAL = '0'
cargo build --locked -j 1 --config 'profile.dev.package.eisplanet.opt-level=0' --example forest_planet_global_play
if ($LASTEXITCODE -ne 0) { throw 'Build fehlgeschlagen' }
$ziel = (cargo metadata --format-version 1 --locked --no-deps | ConvertFrom-Json).target_directory
Copy-Item -LiteralPath (Join-Path $ziel 'debug/examples/forest_planet_global_play.exe') -Destination $probe
Copy-Item -LiteralPath 'docs/abnahme/wald-koopgesten/Spielen.ps1' -Destination $probe
Write-Output $probe
~~~

## Prüfungen wiederholen

PowerShell im Repository, frische Umgebung, gepinnte Abhängigkeiten im Cargo-Cache. Der unveränderte Zielordner der eigenen Installation genügt. Die Beispieltests laufen nacheinander. Die beiden Bildprüfungen benötigen je ein leeres Ziel und sind zunächst ausgeblendet.

~~~powershell
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_INCREMENTAL = '0'
$env:FOREST_ASSET_ROOT = (Resolve-Path -LiteralPath 'assets').Path
$env:FOREST_MAP_ASSET_ROOT = $env:FOREST_ASSET_ROOT
$cpu = @('--locked','--offline','-j','1','--config','profile.test.package.eisplanet.opt-level=0')
$dev = @('--locked','--offline','-j','1','--config','profile.dev.package.eisplanet.opt-level=0')
cargo check --locked --offline -j 1 --example forest_planet_global_play --example forest_gestures_review --example forest_gestures_cpu
cargo check --locked --offline -j 1 --example forest_global_coop_cpu --example forest_global_session_controls_cpu --example forest_global_session_cpu
cargo build @dev --example forest_planet_global_play
cargo test @cpu --example forest_gestures_cpu -- --test-threads=1
cargo test @cpu --example forest_global_map_ui_cpu -- --test-threads=1
$gruppen = @('remote_player::','preview_coop::tests::','control_settings::tests','global_materials::','global_swim_','native_industry_scene::','native_swim::','native_book::product_network_source_tests::','global_session_bridge::','global_session_controls::','preview_scene_contact::','preview_aim::','native_audio::','transport::')
cargo test @cpu --example forest_planet_global_play -- --test-threads=1 @gruppen
$umfeld = @('global_coop_adapter::','global_pad_input::','global_peer_movement::','global_world_time::','global_tool_presentation::','global_preview_audio::','global_village_presentation::','preview_story::','global_story_adapter::','native_session_mouse_tests::','native_split_camera::','native_interface::','native_language::','cozy_hud::','locale::','cozy_menu::','global_movement::','seat_mode_and_beam_axis_are_independent_of_camera','original_lod_has_both_hysteresis_bands_and_seat_override')
cargo test @cpu --example forest_planet_global_play -- --test-threads=1 @umfeld
python -B -m unittest discover -s tools -p 'test_forest_gestures.py' -v
python -B tools/balancing.py --waldgesten
python -B tools/coordination.py validate
python -B tools/tickets.py --alle
~~~

Für den Wiederholungslauf mit dem verifizierten Testordner den Pfad aus der Paketvorbereitung für `$probe` einsetzen. Der folgende Aufruf liest die gepackten Quellen. Für die Bildprüfungen danach wieder den Assetpfad aus dem Repository einstellen.

~~~powershell
$env:FOREST_ASSET_ROOT = Join-Path $probe 'runtime-assets'
$env:FOREST_MAP_ASSET_ROOT = $env:FOREST_ASSET_ROOT
cargo test @cpu --example forest_planet_global_play -- --test-threads=1 native_controls_to_both_papers_and_joint_plan_on_a_real_v10_connection three_distinct_original_pcm_pings_share_one_mutable_ui_voice v12_resync_within_a_live_session_drops_the_duet_and_keeps_fresh_commands session_tests::entry:: moving_tagged_mesh only_real_palm short_oblique_wind_up
$env:FOREST_ASSET_ROOT = (Resolve-Path -LiteralPath 'assets').Path
$env:FOREST_MAP_ASSET_ROOT = $env:FOREST_ASSET_ROOT
~~~

Für die folgenden gezielten Offscreen-Aufnahmen denselben Prüfprozess mit verfügbarer Grafik und einem frischen Ausgabeverzeichnis verwenden. Clip und Hörvergleich benötigen FFmpeg. Im Prüfsystem lag es über das vorhandene Python-Paket `imageio_ffmpeg` vor.

~~~powershell
$out = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
$env:FOREST_GESTURE_REVIEW = Join-Path $out 'spiel'
cargo test @cpu --example forest_planet_global_play -- review_session::connected_high_five_through_original_presenters --ignored --test-threads=1
$env:FOREST_GESTURE_REVIEW = Join-Path $out 'de'
cargo test @cpu --example forest_planet_global_play -- gestures::review_hud::original_fieldbook_and_rigs --ignored --test-threads=1
$env:FOREST_GESTURE_WIDE = '1'
$env:FOREST_GESTURE_REVIEW = Join-Path $out 'en'
cargo test @cpu --example forest_planet_global_play -- gestures::review_hud::original_fieldbook_and_rigs --ignored --test-threads=1
cargo run @dev --example forest_gestures_review -- (Join-Path $out 'rig')
cargo run @dev --example forest_gestures_review -- (Join-Path $out 'clip') clip
$encoder = (Get-Command -Name ffmpeg -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1).Source
if (!$encoder) { $encoder = python -B -c 'import imageio_ffmpeg as ff; print(ff.get_ffmpeg_exe())' }
if (!$encoder) { throw 'FFmpeg fehlt' }
& $encoder -framerate 24 -i (Join-Path $out 'clip/%04d.png') -c:v libx264 -preset medium -crf 18 -pix_fmt yuv420p -movflags +faststart -threads 2 (Join-Path $out 'gesten.mp4')
& $encoder -i assets/audio/menu/back.wav -i assets/audio/menu/focus.wav -i assets/audio/menu/activate.wav -filter_complex '[0:a]volume=0.56,adelay=150:all=1[a];[1:a]volume=0.44,adelay=1050:all=1[b];[2:a]volume=0.68,adelay=1950:all=1[c];[a][b][c]amix=inputs=3:normalize=0,apad=pad_dur=0.35[p]' -map '[p]' -ac 1 -ar 48000 -c:a pcm_s16le (Join-Path $out 'pings.wav')
~~~

## Gemessener Prüfstand

Spielcode `e5c99aed3930b92a58e68f6c824f6b457462b51a` auf Windows, Rust 1.99.1, Bevy 0.20.1. `cc7a3623` enthält die letzte Änderung am High Five. `e5c99aed` gleicht die frühere Ausleihkorrektur an Main an. Die Zeitsteuerung der Sitzungsproben stammt aus `9bc5df31`. Die Prüfungen teilen sich Module und Testfälle. Ihre Zahlen lassen sich daher nicht zu einer Zahl unterschiedlicher Tests addieren.

| Prüfung | Beobachtung |
| --- | --- |
| Native Eingabe und Darstellung, V8 auf V10, Sitz- und Schwimmtests, Steuerung, Industrie, Material, Brücke, Audio, Ziele und Transport | 170 bestanden, 0 Fehler. Zwei ausgeblendete Bildprüfungen liefen separat. |
| Angrenzende Bedienung, Sitz, Kamera, Dorf, Steuergerät, Bewegung, Fortschritt, Ton und Werkzeuge | 77 bestanden, 0 Fehler. |
| `forest_gestures_cpu` | 101 bestanden, 0 Fehler, 1 regulär ausgeblendet. |
| `forest_global_map_ui_cpu` | Auf `e366cf09` bei identischem Karten- und Transportcode 118 bestanden, 0 Fehler, dieselbe Prüfung ausgeblendet. Beide Kartenhälften und Rand zeigen den Partnerwimpel neben der lokalen Raute. |
| Python | 4 Tests bestanden. Balancing-Ausgabe, Prüfung beider Boarddateien und Ticketgraph liefen durch. |
| Originalassets im Compact-Feldbuch | Staging und anschließende Prüfung von 739 Dateien, 377.685.135 Bytes und 3.449 Referenzen. Mit dem verifizierten Ordner von `e17fdc99` und dem neuen Testprogramm bestanden sieben Fälle. Sie decken Menü, Eingabe, Hindernis, Resynchronisierung, PCM-Töne und beide Modellprüfungen ab. Assets und Packskript sind seitdem unverändert. |
| Kompilierung | Das native Testprogramm und das Rig-Beispiel wurden gebaut. `cargo check` für Spiel, Rig-Prüfung und Gesten-CPU bestand. Für das Spiel gab es 29 Warnungen. Zusätzlich kompilierten die drei bestehenden Koop- und Sitzungsbeispiele sowie der gemeinsame Balancing-Leser im Binärziel bei `cargo check` auf `87ba2486`. |
| Offscreen | 4 Aufnahmen der verbundenen Host-Ansicht, je 20 deutsche und englische HUD-Aufnahmen, 20 Einzelbilder des Rigs und 312 Bilder für die Animation. Beide separat aktivierten Rust-Bildtests bestanden. Den kodierten Clip vollständig decodiert. Bei Wiederholung mit dem verifizierten Asset-Ordner waren alle vier Bilder der verbundenen Runde bytegleich. Gegenüber `e17fdc99` änderte sich in dieser Reihe nur `02-contact.png`. |

**Zwei getrennte lokale Prozesse.** `compact_on_foot_opens_from_the_current_pack_and_never_admits_a_fleet` lädt die Menübilder und Schriften, öffnet über `FieldIntent::Host` den echten lokalen Port und liest im Gast über `ForestBookIntent::JoinPrivateFile` eine einmalige private Einladung. Der Gast bekommt keinen Host-Speicherpfad. Beide Rollen starten an der regulären Stelle von Seed 42. Der Gast winkt, der Host antwortet mit seinem Treffpunkt, der Gast quittiert ihn und trennt die Verbindung. Der Host räumt die Anzeige auf. Der Test legt keinen Spielstand an. Derselbe Test kontrolliert die Ablehnung von vier unpassenden Kombinationen mit Solo-Slot, Flotte, Industrie oder Roboterstrom.

Die Probe führt die echten Menübefehle und die beiden Sitzungen auf der CPU aus. Die Rollen erhalten nach der Menüübergabe dieselben fokussierten Testfenster und die gestreamte Spieloberfläche wie im folgenden Test. Keine Messung am physischen Eingabegerät.

**Nahkontakt und Wiederanmeldung.** Der native Test `native_controls_to_both_papers_and_joint_plan_on_a_real_v10_connection` führt zwei Endpunkte in einem Prozess aus. Beide erhalten Bevy-Tasten und Mausereignisse über `native_session_input`, jeweils ein fokussiertes ECS-Fenster und gestreamten Boden. Die Geräteereignisse sind vorgegeben. `tick_scene` führt die eigentliche Simulation aus. Auf der CPU ersetzt eine Bestätigung die gezeichnete Karte. Die separate Renderprobe zeichnet die Host-Ansicht mit den Originalmodellen.

- Der Gast bietet ein High-five an. Erst Enter am Host erzeugt denselben Kontaktplan bei beiden. W beim Gast löst ihn auf. Nach einem Schritt zurück wird ein Jubel abgelehnt. Auf beiden Seiten bleibt die Paarpose aus.
- Der Host ermittelt den ersten echten Schneetreffer aus der bestätigten Gastkamera. Nach der Quittung bleibt das Hilfsziel erhalten. Ein Fund ersetzt es. Das Quittieren des Funds erzeugt nur den Vorschlag. Das gemeinsame Staunen beginnt nach einem zweiten Angebot und Ja.
- Während des Staunens bricht die Verbindung ab. Beim Wiedereinstieg sehen beide leere Karten mit einer frischen Bindung. Winken funktioniert erneut. Die mittlere Maustaste löst einen weiteren Gruß aus. Fokusverlust gibt den Cursor und die Arme frei. Beim erneuten Erfassen bleibt der Kontostand unverändert.
- `moving_tagged_mesh_interrupts_an_accepted_high_five_for_both_roles` verschiebt ein als Hindernis markiertes Bevy-Testmesh auf dem Host nach dem Ja erst vorbei und anschließend durch den Kontakt. Bei freier Sicht bleibt derselbe Plan erhalten. Sobald das Hindernis den Kontakt blockiert, nehmen beide Figuren die Arme zurück. Entfernen des Hindernisses startet die Aktion nicht erneut. Der Gast bekommt ausschließlich den bestätigten Abbruch. Eine weitere Prüfung deckt diesen Ablauf für High Five, Jubel, Dorffest und Staunen einschließlich verspäteter Zustimmung ab.
- `v12_resync_within_a_live_session_drops_the_duet_and_keeps_fresh_commands` unterbricht einen laufenden Kontakt ohne neue Sitzungsnummer. Danach funktioniert eine neue Geste. Die kleineren Socket- und Zustandsprüfungen decken unter anderem wiederholte oder verspätete Antworten, volle Warteschlangen, Sitz- oder Werkzeugwechsel als Entzug der Fußpose, Sichtlinie, Entfernung, Hitzeautorisierung, Befehlszähler und bezahlte Fläche ab.
- Die ausgeblendete Prüfung in beiden CPU-Beispielen betrifft den separaten 100-m²-UFO-Beleg aus E250. Die übrigen gezielten Prüfungen starten keine vollständige Abnahme des Spiels.

**Nachprüfung der Testzeit.** In der ersten Fassung simulierte die Eingabeprobe pro Schritt 33,33 ms, gab dem echten Netz aber nur eine feste Pause von 2 ms. Die beiden Uhren konnten weit auseinanderlaufen. Nach einem erfolgreichen Gesamtlauf scheiterten bei drei isolierten Wiederholungen auf dem Branch zwei Fälle. Einmal war das Ziel beim Empfang des Pings nicht verfügbar und einmal trennte sich die Verbindung vor dem Vorschlag zum Staunen. Auch die getrennte Integrationsprobe zeigte einen Abbruch. Zehn Wiederholungen mit zusätzlicher Diagnose und dem alten Tempo blieben fehlerfrei. Der genaue Auslöser des ursprünglichen Verbindungsabbruchs ist damit nicht eindeutig belegt.

Seit [`9bc5df31`](https://github.com/jan-niklas-sommer/lunar-cleaner/commit/9bc5df317d0fdbbdcfee8355828549508fd56178) gibt die Probe beiden Endpunkten gemeinsam die Zeit eines tatsächlichen Welttakts. Die erste Protokollverletzung bricht den Test direkt mit der Originaldiagnose ab. Eingabefolge, Fristen der Gesten, Bedingungen für gültige Kameras, Bestätigung und alle negativen Erwartungen blieben gleich. Damals bestanden die 164 regulären Fälle der nativen Gruppe erneut, dazu sechs von sechs einzeln gestarteten Wiederholungen von `native_controls_to_both_papers_and_joint_plan_on_a_real_v10_connection`. Verbindungsstörungen auf zwei physischen Rechnern bleiben eine eigene Prüfung.

**Frühere Startprobe.** Das Skript startete die gepackte EXE von `b8ddf34a` für Host und Gast getrennt und mit je einem leeren Testprofil. Vorher absichtlich anders gesetzte Profilvariablen blieben außerhalb des Spielprozesses. Nach jeweils 35 Sekunden antwortete das Waldplanet-Fenster. Das Protokoll meldete jeweils ein Dorf, vier Gebäude, 500 Pflanzen, zwölf Straßen und 504 stabile Wurzeln. Beide Fenster ließen sich regulär schließen, beide Skripte endeten mit Code 0. Der Host legte genau ein privates Verzeichnis an, der Gast keines. Die tatsächliche Einladungsübergabe wurde separat in der CPU-Probe ausgeführt. Die Test-EXE entstand mit unversionierten Belegen im Arbeitsverzeichnis und ist ein Entwicklungsbuild.

Auf diesem Rechner übersprang der Vulkan-Lader die fehlerhafte externe Overwolf-Schicht nach einer Meldung zu `vkGetInstanceProcAddr`. Für ein nicht zugeordnetes Gamepad meldete die Eingabebibliothek die Standardbelegung. In diesen Läufen gab es weder eine physische Controller-Abnahme noch eine Aufnahme des vollständigen Umgebungsmixes.

**Separater HD-Befund.** Das vorhandene Staging mit `--fieldbook --owner-trees --weather` hat 754 Dateien und 3.626 Referenzen verifiziert. `NormalHomebasePlan::place` liefert bei Seed 42 vor dem eigentlichen Menü keinen bestätigten Gesamtplatz für Haus und Hof. Reproduziert in der V16-Probe und bei V17 in allen drei angebotenen Größen. Die Profil- und Terrainregeln dieser Einstiege bleiben unverändert.

## Was offen bleibt

Zwei physische Rechner mit echtem LAN, Verbindungsstörungen und Wiederanmeldung, lange Sitzung mit Speichern und Fortsetzen, produktive HD- und Geländewechsel, bewegte Türen und Fahrzeuge in der vollständigen Originaldekoration, realer Sitzwechsel, physischer Controller und Hörprobe neben Wind, Werkzeugen und Fahrzeugen. Für den Dorfabschluss liegen Zustands- und Bewegungsproben vor. Eine vollständig im Spiel erarbeitete Dorfrestaurierung auf zwei Rechnern steht aus. Diese Prüfung bewertet weder die Release-Leistung noch die Abnahmereife von E250.
