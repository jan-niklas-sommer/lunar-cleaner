# E114 · Kampagnenspeicher und kontrollierte Migration

Teilstand ab 5d9bbab. E112/physische Koop-Abnahme bleibt separat offen. Kein persönlicher Speicherstand auf diesem Entwicklungsweg geöffnet, migriert oder überschrieben.

## Format und produktive Verwendung

Die bisherige einzelne Runde bleibt unverändert: normaler `default_path()`, V1–V3-Reader, V4-Encoder, `EISPLAN1`/isoliertes `EISTEST1` und Netzwerkformat. Ein ausdrücklich benannter neuer Pfad mit Endung `.campaign.eis` aktiviert den Kampagnen-Writer im bestehenden `SaveWork`-Hintergrundprozess. Der produktive Reader erkennt Envelope-Version 5, auch im Menü-Preview. Kein Opt-in per Umbenennen alter Dateien: ein vorhandener Einzelspielstand wird an diesem Namen nicht überschrieben; eine versehentliche Abwärtskonvertierung eines Kampagnen-Envelopes wird abgelehnt. Keine automatische Änderung des Standardpfads. Die bestehenden CLI-Wege `--load-save <pfad> --solo` und `--save-and-exit <neuer-pfad>.campaign.eis` können eine vorhandene Einzelrunde ausdrücklich in eine Kampagne speichern. Für Folgespeichern aus einer geladenen Mehrplanetenkampagne muss derselbe explizite Kampagnenpfad gewählt werden.

V5 enthält einen Envelope wie V4 mit Größen-/FNV-Prüfung. Payload CP01:

- 4 Byte Magic, 16 Byte zufällige Kampagnen-ID, je 8 Byte aktive und nächste (monoton wachsende) Planet-ID, 4 Byte Planetanzahl. Alle Zahlen Little Endian.
- Pro Planet: 8 Byte stabile Planet-ID, 4 Byte Länge, 8 Byte FNV-Prüfsumme, kanonischer unveränderter V4-Rundendatenteil SV41. Keine Pfade oder externen Dateiverweise. 256 Planeten / 256 MiB Gesamtnutzdaten als Implementierungslimit; Fehler statt Abschneiden.
- E102/E112-V4-Snapshot besitzt weiterhin den eingefrorenen Seed, Raster, Generator, Materialdaten, exakten Abtrag, Restwärme und seine autoritative E97/E101-Bilanz. Niemals aus einer alten Flächenbelohnung eine neue Volumenbuchung erzeugen. Gleiche Seeds in zwei Planeten ergeben getrennte IDs. Kein globaler Forschungs- oder Währungsübertrag, bevor die jeweilige neue Kampagnenlogik existiert.
- Lokale Preferences bleiben außerhalb der Kampagne; keine Verbindungs-/Einladungs-/Testprofile im Payload. Der Runtime-Link ist lokal, an den aktuellen SnapshotEpoch gebunden und nicht Teil der Netzwerkregistry.

`save::campaign::{summary, import_planet, load_planet, recover_previous, restore_previous_as}` sind die klaren Anschlüsse für die späteren Kampagnenmenüs/-wechsel. Import erhält echte V4-Bytes unverändert; V1–V3 laufen über den bestehenden historischen Decoder zur kanonischen Flächenwelt V4, werden vollständig geprüft und als neuer Planet gespeichert. Die Originaldatei bleibt unverändert. Mehrplanetenkampagnen erfordern beim Speichern den eindeutig geladenen Planet-Link. Nur die aktive Runde wird beim normalen Save ersetzt; unveränderte Planeten bleiben bytegleich. Eine neue Kampagnendatei aus einer laufenden Runde enthält zunächst nur diesen Planeten. Die UI für Auswahl und offizielle Kampagnenmodi/Erfolge bleibt bei Folgeaufträgen.

## Transaktion und Recovery

Identität und Seed/Raster/Profil werden vor Änderung geprüft. Vor der Veröffentlichung prüft der vorhandene semantische Detached-Validator den neuen Rundenzustand und den bisherigen aktiven Planeten; übrige Einträge sind einzeln längen-/hashgeprüft, beim Wechsel vollständig semantisch geprüft. Temporäre Dateien nutzen unveränderten E228-Writer, fsync, Cancel-Token, Pfad-/E234-Kontrolle und Besitzer-Commit. Die vorherige Generation wird als `<kampagne>.previous.eis` atomar vor der neuen Primärdatei veröffentlicht. Die gültige Primärdatei wird nicht zuerst gelöscht. Der Commit prüft vorher erneut den erwarteten Kopf; gleiche Prozess-/Host-Einzelwriter-Grenze wie E228 (kein vorausgesetzter verteilter Lock über mehrere unabhängige Spielprozesse). Abgebrochene Worker hinterlassen keinen publizierten halben neuen Stand. Abbruch nach Backup-Publikation vor dem Haupt-Rename lässt den bisherigen Primary vollständig erhalten.

Beschädigte Primärdateien werden nicht automatisch durch ältere Daten überschrieben. `recover_previous` lädt den tatsächlich geprüften älteren Stand; `restore_previous_as` prüft alle Planeten exakt und veröffentlicht die vollständige vorherige Generation nur unter **neuem** Namen. FNV erkennt zufällige Beschädigung, ist keine Authentifizierung. Recovery unterstützt auch normalen Load einer explizit ausgewählten Backup-Datei; zum Wiederherstellen der gesamten Kampagne den Copy-Adapter verwenden.

## Prüfplan und tatsächlicher Status

- `cargo test --locked e114_container_roundtrips_ids_and_rejects_bad_nested_sections` – Version-/Abschnittsgrenzen, IDs, alle Bytepräfixe, Prüfsummen, Überlänge und Nachlaufdaten.
- `cargo test --locked e114_marked_campaign_two_planets_backup_cancel_and_recover` – markierter isolierter E234-Fixture-Root, zwei Planeten mit identischem Seed, gezielter Wechsel, unabhängige Kontostände, unveränderte lokale Lautstärkeeinstellung, Backup, Abbruch, korrupter Primary und vollständige Wiederherstellung.
- `cargo test --locked echte_v1_v2_v3_fixtures_bleiben_flaechenwelten_nach_v4_resave` – alle vier eingefrorenen historischen Binärdateien, jeweils zwei V5-Lade-/Speicherzyklen, echte Raster-/Seed-/Masken-/Kontogleichheit.
- `cargo test --locked e228_golden_v4_frozen_fixture_loads_without_rebooking` – unveränderte golden E228-Bytes, V5-Migration, zwei echte V5-Lade-/Speicherzyklen und unveränderter Abtrag/Bilanz/Tilebytes.

Tatsächlich zusätzlich ausgeführt: der aus derselben Rust-Quelle isoliert mit rustc --test übersetzte CP01-Codec samt originalem depth.rs und Negativtest (ohne Bevy-Link/RNG-Konstruktor), 1/1 grün; 10 weitere Tests gefiltert, 0,00 s Testlauf. Der kombinierte Cargo-/Spieltest gehört zum zentralen Buildslot; dieser Teilstand meldet keine unbewiesene Gesamtfreigabe. Technische Pfade und Versionsvertrag sind hier dokumentiert. E114 bleibt bis zum integrierten Nachweis und seinen bestehenden Ticketabhängigkeiten offen.
