# E170 · Deutsch/Englisch: Studio-Textkatalog und native Layoutprobe

**Abgabeumfang:** ausschließlich Vorschläge und überprüfbare Studio-Hilfen. E120 bleibt Besitzer der aktiven Sprache, aller Produktübersetzungen, lokaler Einstellungen und der Host-/Gast-Kommunikation. Beim Beginn am integrierten `d9bbde3` gab es noch keine `src/ui/locale.rs`; E120 stand auf offen. Deshalb wurden semantische, einzeln rückverfolgbare **Schlüsselvorschläge** erstellt, keine zweite produktive Übersetzungsdatenbank.

## Katalog und Prüfer

- [catalog.toml](../../../tools/studio/locale/catalog.toml): 387 englische/deutsche Texte mit semantischen Schlüsseln, Kontext, exakter bisheriger Quellzeichenfolge, Quelldatei und benannten typisierten Variablen. Bereiche `home.*`, `onboarding.*`, `coop.*`, `pause.*`, `settings.*`, `save.*`, `shop.*`, `hud.*`, `catalog.<bestehende ID>`, `material.<bestehende ID>`, `biome.<bestehende ID>`.
- [source-audit.json](source-audit.json): 387/387 Quellanker gefunden, jeweils mit Ursprungszeilen; alle 98 DE-/EN-Kontrollbreiten und fehlende/zusätzliche Variablen geprüft, **0 Fehler**. Die weiteren 78 Kandidaten werden absichtlich nicht verschwiegen: überwiegend technische Diagnose-/Validierungs-, interne Entity- oder Netzwerkformatfragmente, teilweise rohe Fehlerursachen, die im Produkt erst durch E120 typisiert werden müssen. Dies ist ein reproduzierbarer lexical-source audit der untersuchten Dateien, ausdrücklich kein Vollständigkeitsversprechen für das gesamte künftige Spiel.
- [validate.py](../../../tools/studio/locale/validate.py): reproduziert den Source-Bericht aus der aktuellen Arbeitskopie. Unauffindbare Literale, doppelte Schlüssel, falsche Variablensätze, nicht unterstützte Typen oder Bedienelemente außerhalb des vorgesehenen Breitenbudgets führen zu Exit 1. Sobald die produktive E120-Datei vorhanden ist, meldet der Prüfer den Reconciliation-Bedarf, statt eine parallele Quelle still weiterzuführen.
- Längste Kontrollen im 17px-Fira-Sans-Body-Font einschließlich Padding: DE `Spielstand speichern/ersetzen` 264 logische px, `Kein gültiger Einladungscode` 254 px; EN `Save / replace saved game` 235 px. Im Test sind 360px für große Bedienelemente und bis 205px pro Shop-Tab vorgesehen; Umbruch/mehr Platz auf schmaleren Flächen statt kleiner Schrift oder Abschneiden. Der statische Fonttest ersetzt nicht die native Fensterprüfung.

## Rust-Schnittstelle für Studio-Module

[**src/studio/locale.rs**](../../../src/studio/locale.rs) nutzt die bereits gepinnten serde/toml-Abhängigkeiten. Keine Registrierung in main.rs, kein Preferences-Writing, kein Netzwerkpfad. `Catalog::proposals()` lädt die geprüften Vorschläge für ein isoliertes Example. Alternativ `Catalog::parse(toml)` für zukünftige Standalone-Adapter; keine stille Sprach- oder Schlüssel-Fallbacklogik.

```rust
use locale::{Catalog, Language, Value, MoneyStyle, MetricUnit};
let catalog = Catalog::proposals()?;
let buy = catalog.text("shop.button.buy", Language::En)?;
let price = catalog.render("shop.quote.price", Language::De, &[
    ("price", Value::Money(0.30, MoneyStyle::ExactPrice))
])?;
let invitation = catalog.render("coop.invite.code", Language::En, &[
    ("code", Value::Raw("TEST-12AB"))
])?;
let batch = catalog.completed(Language::En, 3, 77)?;
let volume = locale::quantity(0.0002, MetricUnit::Volume, Language::En)?;
```

Der Formatter prüft deklarierte Variablen beider Sprachen **exakt**, nicht nur Teilmengen. Unbekannte Schlüssel, fehlende, zusätzliche, doppelte, falsch typisierte und nichtendliche numerische Werte sind Fehler. Platzhalter werden nicht rekursiv ausgewertet; unveränderte Codes, Adressen, Pfade oder technisch vorformatierte Werte laufen als `Raw`. `Text` transportiert bereits lokalisierte semantische Fragmente. Zahlen-/Geldformate unterscheiden DE/EN (z. B. 9.652,1 / 9,652.1). `MoneyStyle` trennt Ledger-, verfügbare Balance- und exakte Preisvorschau; **niemals** Preise daraus ableiten oder Kaufentscheidungen mit formatierten Zahlen treffen. E120 behält die bestehenden autoritativen Quantisierungs-/Präzisionsregeln des Spiels. Einheit bleibt SI (SWE, m², m³, cm³, mm³, m/s, kWh etc.); kein Volumen als Fläche. Sprachform ändern, nicht Messgröße. Singular für ein fertiggestelltes Feld mit dessen konkreter ID, Plural für mehrere; 0 erzeugt keine falsche Fertigmeldung.

## Reproduzieren

```powershell
# Im eigenen Worktree; Python >= 3.11 mit Pillow und vorhandenem Schriftasset.
python -B tools/studio/locale/validate.py --out docs/studio/e170/source-audit.json
# Cargo-Lease nötig, keine neuen Projektabhängigkeiten.
$env:CARGO_TARGET_DIR='C:\dev\eisplanet-graphics-target'
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_INCREMENTAL='0'
cargo rustc --locked --offline --example studio_e170 -j4 -- --cfg eisplanet_e170_audit
& "$env:CARGO_TARGET_DIR\debug\examples\studio_e170.exe" --self-test
```

Der native EXE-Selbsttest durchlief sämtliche 387 Keys für beide Sprachen, fehlende Variablen, ungültige Typen, doppelte/zusätzliche Parameter, unveränderte Raw-Werte sowie Plural-/Einheiten-/Zahlgrenzen. Erfolgreich mit der R1-EXE, siehe gesonderte Native-Nachweise nach dem finalen Layoutlauf.

Nach isolierter GPU-Freigabe fünf UI-Fälle × zwei Sprachen in Bevy 0.20.1 und gepinntem Lunex. Bestehende Fira-Schriften und gezeichnete, native SVG-Raster (Glutchen und Werkzeuge) lesend wiederverwendet; keine externen Downloads, keine kopierten Produktionsassets, kein neues Font-/Icon-Lizenzproblem. Das Example benutzt dieselben Farben und Body-Typografie, native Bevy-Buttons und von Lunex berechnete Panelgrenzen. Es ist eine eigenständige Layoutprobe, kein aktiver Spiel-/Shop-/Host-/Save-Ablauf. Testadresse und Code sind erkennbar fiktiv; keine echte Einladung oder persönliche Daten. Geprüft werden tatsächliche sichtbare Text-/Button-Grenzen, Fonts, geladene Icons und 1280 × 720 physische Fenstergröße (150 % Desktop-DPI).

**R1-Befund:** Echte native Frames zeigten Taffy-Min-Content-Umbrüche in mehrteiligen Buttonbeschriftungen. Dadurch gerieten Footer außerhalb der 720p-Grenzen; Adress- und Code-Textbreiten fielen teilweise auf null. Die native Prüfroutine meldete diese Fehler korrekt. Revision R2: Textlayouts der Bedienelemente auf intrinsische, nicht abgeschnittene Breiten gesetzt und Shop-Kopfzeile verdichtet, Monospace-Felder und Bedienhinweise mit voller intrinsischer Breite. Der folgende R2-/R3-Nachweis bestätigt die Korrekturen zusätzlich im gerenderten Spielbild.

## Finale native Prüfung R3 – PASS

Der koordinierte DEV-Build R3 lief in 10,09 s ohne Compilerwarnungen, der Rust-Selbsttest erneut erfolgreich. **Alle zehn realen 720p-Fensterscreens wurden visuell geprüft und haben keine abgeschnittenen Bedienelemente, keine fehlenden Glyphen-/Iconblöcke und keine Überläufe.** Nativer Renderer NVIDIA GeForce RTX 5080, Vulkan, Windows 11. Die Messroutine prüft die tatsächlichen Text-/Glyphenrechtecke innerhalb des sichtbaren Panels und die vollständigen Beschriftungen in ihren realen Button-Grenzen. Sie wartet auf die geladenen Fonts und Icons, erfasst danach den unmanipulierten Bevy-Framebuffer und beendet sich erfolgreich. Sichtbefund und technische Prüfung stimmen überein.

| Szene | Deutsch | Englisch | Native Texte / Controls je Sprache |
| --- | --- | --- | ---: |
| Einstieg/Hauptmenü | [DE](native/home-de.jpg) | [EN](native/home-en.jpg) | 16 / 7 |
| Koop Host/Gast, Eingaben | [DE](native/coop-de.jpg) | [EN](native/coop-en.jpg) | 19 / 6 |
| Shop mit realen Werkzeugsymbolen | [DE](native/shop-de.jpg) | [EN](native/shop-en.jpg) | 20 / 8 |
| HUD/Einstiegshilfe, Mengen/Ein-/Mehrzahl | [DE](native/hud-de.jpg) | [EN](native/hud-en.jpg) | 16 / 0 |
| Stressprobe langer Bedienelemente | [DE](native/stress-de.jpg) | [EN](native/stress-en.jpg) | 16 / 10 |

R2 hatte bereits 10/10 technisch grüne Fenster; die Sichtprüfung fand jedoch einen unnötig dreizeiligen HUD-Messwert sowie im Shop eine optisch kaufbare Aktion trotz fehlender Mittel. R3 setzt den HUD-Wert einzeilig, zeigt konsistente Testmittel und trennt gedeckten Kauf optisch und technisch (`InteractionDisabled`) von der nicht finanzierbaren Option. Die Einladungskontrollen ohne gültigen Code sind ebenfalls als deaktiviert dargestellt. Die finalen R3-Bilder zeigen diese Korrekturen ohne kleinere Schrift. Die Beispielwerte sind Layoutfixtures und **keine Änderung der Spielbalance**.

**10/10 native Layoutchecks, insgesamt 174 Textknoten und 62 Buttoninstanzen in beiden Sprachen, 0 Fehler, 0 fehlende Medien, Exit 0.** Siehe [native Summary mit EXE-/PNG-/JPEG-/Log-SHA256](native/summary.json), [native Logbeispiele Shop DE](native/shop-de.log) und [HUD EN](native/hud-en.log), [echter EXE-Selbsttest](native/self-test.txt) und [Source-/EXE-Hashes](native/build-provenance.json). JPEG-Kopien sind vollformatige 1280 × 720-Belege, keine grafische Nachbearbeitung. Die originalen PNGs bleiben außerhalb von Git.

Buildprovenienz: R1 `639c7c4235c0dc750eb0ba35296d0c3f0de4b25fe0bcf107b13470f3c1e829ca` (Layoutfehler erkannt), R2 `727fc4b87a6358056ce8dfd2d4e118f6967301581b9511c2924e4f391f6896a2` (technisch grün, siehe Restschwächen oben), akzeptierter E170 R3 `44fcac0b80794b7bff160795985ea279d636e5b02d0cff47de8c6f1f32663ffd`. Das tatsächlich verwendete R3-Example ist nicht der Produktbuild; die abgenommenen Texte sind Studio-Vorschläge.

```powershell
# Im eigenen Worktree, nur bei zugeteilter GPU und mit frischem externem Ausgabeordner:
$root='C:\dev\eisplanet-graphics-target'
python -B tools/studio/locale/run_layout_audit.py --exe "$root\build-e170\studio_e170-r3.exe" --sha 44fcac0b80794b7bff160795985ea279d636e5b02d0cff47de8c6f1f32663ffd --repo C:\dev\eisplanet-e170 --out "$root\proof-e170-r3"
python -B tools/studio/locale/pack_layout_proof.py "$root\proof-e170-r3" docs/studio/e170/native
```

Der Paketierer akzeptiert ausschließlich alle zehn erfolgreich gelaufenen Fälle, prüft Original-PNG-/Log-SHAs und einheitlichen Buildhash. Bei Wiederholung einen neuen Ausgabeordner verwenden. Kein Nutzerprofil, keine EXE und kein Spielstand gelangen ins Repository.


## Übergabe an E120 / E181, E182, E184 und E189

- E120 entscheidet über die übernommenen IDs und gleicht sie mit den **tatsächlich** aktiven Sprachschlüsseln ab. Keine produktiven Dateien durch E170. Sprachumschaltung pro Client, lokale persistierte Einstellung und Hostkaufprüfung mit unterschiedlich eingestellten Spielern obliegen dem Kernteam.
- Aktuelle Vergleiche mit sichtbaren deutschen Strings (z. B. `entry.label.starts_with("Kaufen")`, Erfolgserkennung über `text == "Kopiert."` oder `"Spielstand gespeichert:"`) müssen vor der echten Umschaltung auf semantische Zustände/typisierte Events migriert werden. Label dürfen nicht Teil der Logik sein. Nicht lokalisierte Netzwerk-Fehlerursachen sind Rohdaten, keine Übersetzung durch den Gast; stattdessen strukturierte Error-Codes plus Argumente. Hostentscheidungen und Einladungscodes niemals übersetzen.
- E181: für Tastatur-/Controller-Text und Bildschirmproben die semantischen Schlüssel verwenden; adapterseitig Abbildung vom tatsächlichen Input-Binding auf Gerätebezeichnung. Vorhandene Regeltexte erwähnen WASD/Strg/Ctrl und Tasten, nicht blind die DE-Lokalisierung als Bindung behandeln.
- E182: Grafik-/Barrierefreiheitsprofile verwenden die vorhandenen settings.*-Schlüssel und dieselbe Message-API, statt die Sprachverwaltung im Displaymodul zu duplizieren. Neue Profilnamen, Vorschau, Bestätigung und timed rollback als eigene semantische Schlüssel vorschlagen. E184: onboarding.* und hud.* an tatsächlich gelieferte Zustände (neuer Spieler, späterer Gast, Kauf erledigt) koppeln, dieselben catalog.-IDs für die Werkzeugbezeichnung, keine zweite Sprachdatenbank. Neue Meldungen erst mit E120-Schlüsselentscheidung ergänzen; lange deutsche Texte mit gleicher Body-Größe, native 720p/UW und Eingabefokus prüfen.
- E189 kann dieses reine Studio-Modul über die dateibasierte Modulschnittstelle einbinden; E191 produktive Abnahme durch das Kernteam. E170 belegt weder fertige Runtime-Lokalisierung noch die spätere gemeinsame Koop-/Controller-Abnahme.
