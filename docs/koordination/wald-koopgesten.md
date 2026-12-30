# Feldpost auf dem Waldplaneten · Übergabe an Lasses Dot

**Branch** [feature/wald-koopgesten](https://github.com/jan-niklas-sommer/lunar-cleaner/tree/feature/wald-koopgesten) · **Spielcode** `b8ddf34ab9aca990d99fbe77eedcc2b4d7cfbf52` · **Vergleichsbasis** `3e0f870860beee4de4d5c23ab60f55a481f1205d`

**Commit mit Startskript und Belegen** [`bf4a37bb589bc7446d3847040c01cea81ee3b541`](https://github.com/jan-niklas-sommer/lunar-cleaner/commit/bf4a37bb589bc7446d3847040c01cea81ee3b541). Der anschließende [Teststand `9bc5df31`](https://github.com/jan-niklas-sommer/lunar-cleaner/commit/9bc5df317d0fdbbdcfee8355828549508fd56178) verbessert ausschließlich die Zeitsteuerung und Fehlerdiagnose der CPU-Proben. Der letzte Commit enthält die Nachprüfung und diese Notiz.

[Bedienung und Prüfprotokoll](../abnahme/wald-koopgesten/README.md) · [Animation im Originalrig](../abnahme/wald-koopgesten/gesten.mp4) · [Kontakt in der Host-Sicht](../abnahme/wald-koopgesten/02-contact.png) · [Hilfeping](../abnahme/wald-koopgesten/hilfeping-de.png)

Externer Auftrag von Lasse. Diese Notiz liegt auf dem Feature-Branch. Die [Boardregeln](README.md) reservieren beide Teamdateien und ihre Inbox für die jeweiligen Hauptagenten. Die Notiz ist für die Weitergabe über Lasse an seinen Dot bestimmt. Es gibt keinen Eintrag im Namen eines Teams. Keine Änderung an `main`, an Team-Slots oder am Ticketstatus. E206–E209 dienen als historische Referenz. Die spielbare Route ist die bestehende erweiterte Feldbuchrunde mit Host und Gast auf ForestSurfaceV1. Die lokale zweite Ansicht bleibt beim vorhandenen Eingabepfad. Das Paket übernimmt die Regeln von E206–E209 für den aktiven Waldplaneten. Weder der alte Voxelmodus noch die historischen Eingabe- und Sitzsysteme sind Laufzeitabhängigkeiten.

## Was integriert wird

- **Einstieg und Eingabe.** `native_product::install_fieldbook_session` installiert über `native_visuals::remote_player` die Gesten. `step` liest die aktuelle Eingabe zwischen `native_session_input` und `native_session_dispatch`. Belegte Tasten, akzeptiertes Gamepad, Fokus, Menüs, Karte und Sitz haben Vorrang. Die Lasche nimmt ein Ja oder Nein erst an, wenn sie die zugehörige Einladung mit genau dieser Kennung bereits gezeigt hat.
- **Verbindung.** Die neuen Varianten hängen am Ende von `GuestActionRequest` und `HostActionReply`. Sie nutzen die bereits gebundenen V8-Ereignisse über `PreviewCoopHost/Guest`, `global_coop_adapter` und `GlobalSessionBridge`. Das geht auch beim V10-Katalog. Der Host begrüßt zuerst. Nur die Aushandlung kann bei Überlast erneut angestoßen werden. Ältere Gäste ignorieren unbekannte optionale Antworten. Die Nachrichten übertragen weder laufende Knochenpositionen noch Bestellungen oder Wärmefreigaben. Verbindung und Speicherformat bleiben bestehen.
- **Autorität.** Zwei Rollen im vorhandenen Welt-, Peer- und Sitzungsbezug, je eine aufsteigende Befehlsnummer und ein letzter bestätigter Zustand. Der Host prüft anhand der bestätigten Weltzeit und beider Bodenposen, ob Entfernung, Ausrichtung, Sichtkontakt, Ausrüstung und Treffpunkt zusammenpassen. Antwort, Rückzug und Quittung referenzieren nur den sichtbaren Vorgang. Verschiebt sich während des Kontakts ein markiertes Hindernis, prüft dieselbe Szenenabfrage die Sichtlinie und beide Wege zum vereinbarten Punkt erneut. Ein Widerruf in derselben Sitzung beendet beide Posen. Bei Rejoin werden Angebote und Markierungen verworfen. Die V8-Grenzen von 128 bzw. 512 Bytes bleiben erhalten.
- **Gestaltung.** Das vorhandene Arm-Rig, die Kopf- und Fingergelenke und die Handmodelle aus `EgoView` erhalten zeitlich begrenzte Posen nach Werkzeug- und Schwimmdarstellung. Vor dem nächsten Gangschritt wird die normale Stellung wiederhergestellt. Keine Bewegung von Figurenwurzeln oder Kamera. Die Partner-Markierung in der bestehenden Kartenprojektion lässt die lokale Raute stehen. Drei vorhandene Cozy-Icons kommen mit ins Feldbuchpaket. `MenuQueue` und `SessionMenuAudio` verwenden die originalen UI-Samples samt bestehender Lautstärkegruppe.
- **Anlässe.** „Hier auftauen“ braucht den ersten tatsächlich verschneiten Treffer. Ein vollständig freigelegter markierter Bodenpunkt, neue Lichter, Bewohnbarkeit oder der Planetenerfolg schlagen Jubel vor. Die Zahl restaurierter Dörfer löst die Dachgeste als Vorschlag aus. „Fund zeigen“ markiert den ersten sichtbaren Treffer. Erst „Gesehen“ bietet gemeinsames Staunen an. Auch dann sind Einladung und Antwort erforderlich. Das Paket führt keine zusätzliche Fund-, Projekt- oder Belohnungslogik ein.
- **Einstellungen.** `[waldgesten]` und `bewegung.interaktion_m` aus `assets/balancing.toml`, typisierte Prüfung und `python -B tools/balancing.py --waldgesten`. Der Gast verwendet die vom Host gesendeten Zeitfenster und Ziele.

## Abgegrenzte Voraussetzungen

- `c1d25a9f1ce57565073f70703ea7c11167eab190` behebt den beim Verbindungsversuch reproduzierten Abbruch des konfigurierten V10-Katalogs. Der bestehende Plasmawerfer steht auf 100 m. Nur für konfigurierte Geschosse steigt die strukturelle Obergrenze für Angebot und Flugmeldung auf 128 m. Direkte Strahlen und V9 bleiben bei 60 m. Getestet sind Katalog und Nachrichten. Die reale 100-m-Wirkung und Darstellung bleiben gesondert zu prüfen, insbesondere die Abtastung und die vorhandenen 60-m-Grenzen in `global_object_heat.rs`, `global_heat.rs`, `preview_aim.rs` und `forest_session_remote_tool_fx.rs`.
- `4821a2d719f5834fe1992d49b7b6f0c1e1f706fb` enthält genau die beiden von Lasse separat freigegebenen Buildkorrekturen. Das Industriemodell wird als Ressource gelesen. Die erste Bildausleihe endet vor der Palettenänderung.
- `178f800b4463a4e4e7045daf8b4cab034f193baf` enthält das Spielpaket. `807347e6` trennt die Anschlüsse von parallelen Import- und Topologieänderungen. `0829f38a` beendet Gesten bei Wiederaufnahme derselben Sitzung und begrenzt die Wiederholung der Begrüßung.
- `e0ae8145` berücksichtigt den neuesten bestätigten Zeitpunkt und prüft Tastatur, Maus und Fokusverlust. `73e9680b` und `e366cf09` begrenzen die Flottenprüfung im Feldbuch auf auswählbare Rollen. Der bestehende V10-Start zu Fuß mit Compact Extended, ohne Solo-Slot, Industrie oder Host-Flotte, wählt bei beiden Rollen keine Flotte. Dieselben E288-Prüfungen schützen weiterhin alle Flotten. Die Auswahl der Speicherpfade bleibt beim vorhandenen Resolver einschließlich der parallelen Paged-Erweiterung.
- `87ba2486` hält nur den Menütest mit beiden Signaturen des Feldbuchs ausführbar. Sobald die neue Version Basis ist, genügt im Test die lange Signatur mit abgeschaltetem Paged Ground.
- `b8ddf34a` widerruft auch bereits angenommene Gesten beim Auftreten eines echten Hindernisses. Bevy meldet Änderungen der Kontaktobjekte. Bei unveränderter Szene entfallen erneute Dreiecksabfragen.

## Tatsächliche Prüfungen

| Nachweis | Ergebnis |
| --- | --- |
| Rust und Bevy auf Windows | Entwicklungsbuild und `cargo check` bestanden. Im Spielbuild gab es 29 Warnungen. |
| Native Tests | 164 bestanden und 0 fehlgeschlagen. Die zwei separat aktivierten Bildprüfungen liefen ebenfalls durch. Weitere 77 Tests zu den angrenzenden Systemen bestanden. |
| CPU-Beispiele | 97 bestandene Gesten- und Protokolltests. 118 bestandene Kartentests auf `e366cf09` mit identischem Kartencode. Beide Beispiele blenden denselben fachfremden UFO-Großflächentest aus. Die Zahlen der Gruppen überschneiden sich. |
| Tatsächliche Verbindung | Zwei lokale Menüprozesse mit privater Einladungsdatei, zusätzlich Host und Gast über zwei echte lokale Endpunkte mit Bevy-Eingaben. Abklatschen erst nach Zustimmung, Ablehnung, Rückzug, Gehen, bewegter Blocker, Fokusverlust, erneute Freigabe, Ping und Quittung, Abbruch beim Staunen, Wiedereinstieg und Resynchronisierung ohne veraltete Pose. |
| Paket | 739 Spieldateien und 3.449 Referenzen verifiziert. Fünf gezielte Wiederholungen mit dem gepackten Ordner bestanden. Host und Gast starteten einzeln über das Skript und beendeten sich nach regulärem Schließen mit Status 0. Das Startprotokoll enthält Warnungen zur externen Vulkan-Schicht und zur Gamepad-Belegung. |
| Nachweise | Vier bytegleich wiederholte Bilder aus der verbundenen Runde. Deutsches HUD in 1280 × 720, englisches HUD in 2560 × 1080. Separater Rig-Clip mit 312 vollständig dekodierten Bildern und 13 Sekunden Laufzeit. Getrennte Hörprobe mit den vorhandenen Menügeräuschen. |
| Quellen | Vier bestandene Python-Tests. Balancing-Ausgabe, Board, Ticketgraph, Format der neuen Rust-Module und Git-Diff geprüft. |

**Nachprüfung der Verbindung.** In der ursprünglich beschleunigten CPU-Probe traten bei Wiederholung ein abgelehntes Ziel und ein vorzeitiger Disconnect auf. Der Zeitpunkt der Abbrüche ließ sich nicht eindeutig auf ein einzelnes Paket zurückführen. Mit der an der realen Uhr ausgerichteten Probe bestanden die 164 regulären Tests erneut und der vollständige Eingabe-, Fund- und Wiedereinstiegsfall lief zusätzlich sechsmal hintereinander durch. Die Kamera- und Netzprüfungen im Spiel sind unverändert. Die Prüfungen liefen auf einem Rechner. Der Testaufbau und die Befehle stehen im [Prüfprotokoll](../abnahme/wald-koopgesten/README.md).

## Integration und offene Prüfungen

Der eigene Worktree begann auf `0249b81a`. Vor dem ersten Commit wurde er auf `3e0f8708` vorgezogen. Inzwischen enthält `origin/main` auf `12d2b174` mit `0544c692` unter anderem neue Speicher- und Netzprüfungen. Bis zum erneuten Abgleich auf `6da24ab7` gab es anschließend Änderungen für E311 ohne weiteren Spielcode. Der Abgleich beider Teamdateien zeigte keine aktive Reservierung für die unten genannten Pfade. `git merge-tree --write-tree origin/main HEAD` konnte die Quellstände lokal ohne Textkonflikte kombinieren. Die folgenden Punkte sind vor einer Übernahme durch das Kernteam zu beachten.

- **Build auf dem neueren Main.** Die lokale Kombination nach `0544c692` ergab 19 Compilerdiagnosen in vier weiteren Bereichen. In `examples/support/forest_session_industry_runtime.rs` fehlen die Zeittypen, in `src/forest_planet/global_paged_replica.rs` verlangt die Fehlerabbildung bei `ReplicaError` ein nicht implementiertes `Display`. In `src/forest_planet/global_object_frost.rs` wird über `&MarkStore` iteriert. In `src/forest_planet/global_materials.rs` braucht die neue Partner-Habitatmaske eine veränderliche Bindung. Die vier versuchsweisen Korrekturen wurden ausschließlich in einer isolierten Prüfkopie angewandt. Mit genau diesen vier Eingriffen an den 733 verglichenen Build- und Quelldateien bestanden in der getrennten CPU-Probe 100 gezielte Tests, zwei Bildprüfungen waren ausgeblendet. Enthalten waren die zusätzlichen Prüfungen der seitenweisen Replikation und des bewegten Hindernisses. Der Eingabe- und Wiedereinstiegsfall bestand außerdem drei einzelne Wiederholungen. Für diese Probe stammen die Assets vom Feature-Branch. Der neuere Bodenshader aus Main wurde dabei nicht gezeichnet. Dieser Befund ist keine Abnahme des kombinierten Spiels. Die zwei früher freigegebenen Reparaturen in `4821a2d7` betreffen andere Stellen.
- **HD.** Die V16-/V17-Startprobe mit den Originaldateien scheitert vor dem Menü bei `NormalHomebasePlan::place`. Mit V17 und Seed 42 gibt es bei `small`, `medium` und `large` keinen bestätigten trockenen Gesamtplatz für Haus und Hof. Baumbank, Platzierung und alle Schutzprüfungen sind unverändert. Die geprüfte Compact-Extended-Fußrunde braucht kein HD-Hofprofil.
- **Restnachweise.** Zwei physische Rechner, echtes LAN mit Störungen und Wiedereinstieg, Speichern und Fortsetzen, Wechsel in Fahrzeuge und HD-Welten, bewegliche Originalobjekte und LOD, vollständiger regulärer Dorferfolg, physisches Gamepad und Hörprobe neben Wind, Werkzeugen und Motoren. Das [Prüfprotokoll](../abnahme/wald-koopgesten/README.md) trennt CPU, gezielte Aufnahmen und offene Spielabnahme. Playtest-Feedback ausstehend. Keine Freigabe für E250 oder einen Release.

## Geänderte Dateien

Vollständiger Umfang auf diesem Branch gegenüber `3e0f8708` einschließlich dieser Notiz. Die 49 Quell-, Konfigurations- und Testdateien sind mit `9bc5df31` festgelegt. Die übrigen zwölf Dateien enthalten die Prüfanleitung, das Startskript, die gezielten Aufnahmen und die Übergabe. Die EXE und der Asset-Ordner sind nur lokal im Entwicklungsbuild enthalten.

~~~text
assets/balancing.toml
docs/abnahme/wald-koopgesten/00-rest.png
docs/abnahme/wald-koopgesten/01-invite.png
docs/abnahme/wald-koopgesten/02-contact.png
docs/abnahme/wald-koopgesten/03-withdraw.png
docs/abnahme/wald-koopgesten/README.md
docs/abnahme/wald-koopgesten/Spielen.ps1
docs/abnahme/wald-koopgesten/fund-en.png
docs/abnahme/wald-koopgesten/gesten.mp4
docs/abnahme/wald-koopgesten/handschuhe.png
docs/abnahme/wald-koopgesten/hilfeping-de.png
docs/abnahme/wald-koopgesten/pings.wav
docs/koordination/wald-koopgesten.md
examples/forest_gestures_cpu.rs
examples/forest_gestures_review.rs
examples/support/forest_fieldbook_session.rs
examples/support/forest_session_gestures/display.rs
examples/support/forest_session_gestures/entry.rs
examples/support/forest_session_gestures/fieldbook.rs
examples/support/forest_session_gestures/fieldbook_tests.rs
examples/support/forest_session_gestures/mod.rs
examples/support/forest_session_gestures/posing.rs
examples/support/forest_session_gestures/review.rs
examples/support/forest_session_gestures/review_hud.rs
examples/support/forest_session_gestures/review_session.rs
examples/support/forest_session_gestures/scene.rs
examples/support/forest_session_gestures/session_tests.rs
examples/support/forest_session_gestures/tests.rs
examples/support/forest_session_industry_scene.rs
examples/support/forest_session_remote_player.rs
examples/support/forest_session_remote_tools.rs
examples/support/forest_swim_view.rs
src/balancing.rs
src/forest_planet/control_settings.rs
src/forest_planet/coop_gestures/authority.rs
src/forest_planet/coop_gestures/authority_tests.rs
src/forest_planet/coop_gestures/ik.rs
src/forest_planet/coop_gestures/ik_tests.rs
src/forest_planet/coop_gestures/inbox.rs
src/forest_planet/coop_gestures/joints.rs
src/forest_planet/coop_gestures/loopback.rs
src/forest_planet/coop_gestures/motion.rs
src/forest_planet/coop_gestures/motion_tests.rs
src/forest_planet/coop_gestures/settings.rs
src/forest_planet/coop_gestures/wire.rs
src/forest_planet/global_action_wire.rs
src/forest_planet/global_coop_adapter.rs
src/forest_planet/global_equipment_wire.rs
src/forest_planet/global_map_adapter.rs
src/forest_planet/global_map_ui.rs
src/forest_planet/global_materials.rs
src/forest_planet/global_session_bridge.rs
src/forest_planet/global_session_controls.rs
src/forest_planet/global_swim_pose.rs
src/forest_planet/global_swim_view.rs
src/forest_planet/preview_coop.rs
src/forest_planet/transport.rs
tools/balancing.py
tools/forest_fieldbook_assets.py
tools/forest_preview_assets.py
tools/test_forest_gestures.py
~~~
