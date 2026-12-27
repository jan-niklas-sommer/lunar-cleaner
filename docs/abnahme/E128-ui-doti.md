# E128 · Forschungsjournal / Research journal

UI-Teilstand ab a31642d mit lokalem Backend-Commit 3625bab. Bestehende E113-Preis-/Wirkungsprofile, E128-Freischaltungstopologie und Ledger bleiben einzige fachliche Quelle. Keine zusätzlichen Assets außer den vorhandenen abgenommenen originalen Cozy-Icons. Keine Mutation von Gameplay, Forschung, Wallet, Netzwerk-/Save-Schema oder InputMode durch dieses Modul. Kein vorweggenommenes Gameplay- oder Sichturteil.

## Menüanschluss und autorisierte Kaufabsicht

- `src/ui.rs: pub mod research;` und einmal `ui::research::ResearchUiPlugin` zentral anmelden. `ResearchArt` lädt exakt fünf angenommene Cozy-Pfadillustrationen und Teamgeld-Icon. `build_tree(parent, &ResearchPage, LocalLanguage, Option<&ResearchArt>, Option<logical_inner_width>)` innerhalb des vorhandenen Cozy/Lunex-Feldbuchs (Root ist Besitzer von Öffnen, Zurück, Scroll, Fokus, InputMode). `capture_world(&World)` oder `ResearchPage::capture(ResearchState, Ledger, ResearchUiAccess, pending)` erzeugt das unveränderliche View-Modell. Bei neuen echten Angeboten/Bestätigungen, Modus/Sprachwechsel bzw. maximal bei neuer gemessener Sekunde aktualisieren; vorhandene logische WidgetKey-Fokuswiederherstellung beim Neuaufbau verwenden.
- Tatsächlich vorhandenes Host-/Gast-Kampagnenprofil und Konto nötig; ohne diese keine frei erfundenen Knoten/Nullguthaben. Lesbare Voransicht bleibt bei fehlendem Kaufanschluss, aber alle Kaufaktionen sind inaktiv. `ResearchUiAccess { enabled: false }` ist Standard; nur der tatsächlich verdrahtete autoritative Auftragspfad darf den Zustand aktivieren. Vor Submit noch einmal gegen aktuelle Ressourcen, Native InteractionDisabled, Playing, Menu/Shop-Eingabemodus, SnapshotEpoch und echte Quote geprüft.
- Native Button/TabIndex/Activate und gemeinsamer bestehender Fokus/Gamepad-Weg. Gesperrte/erworbene Ränge bleiben sichtbar und erklären ihren Zustand, jedoch keine aktivierbaren/unsichtbaren Tab-Ziele. Der Observer schreibt nur die typisierte lokale Bevy-Message `ResearchPurchaseIntent { target, epoch, token }` (kein Client-PlayerId oder OrderId; token ist rein lokale Korrelation). Der zentrale Adapter vergibt unverändert den authentifizierten bestehenden Action-OrderId und reicht die exakte Stufe als Ziel an ResearchState::purchase. Bei Solo-Pause verarbeitet der bestehende Simulationspfad die Anforderung erst beim nächsten tatsächlich laufenden Tick.
- Maximal ein ausstehender UI-Request; bis korrelierter wirklich bestätigter eigener Antwort/Sendeabbruch keine neue lokale Kaufaktivierung. `ResearchPending::finish(original_intent)` akzeptiert ausschließlich exakt denselben Token+Epoch+Ziel; fremde oder verspätete ähnliche Antwort zählt nicht. Adapter korreliert den Token mit **seiner** tatsächlichen OrderId und Host-Receipt. Bei fehlendem Adapter/anderem Snapshot alte lokale Pending-Absicht verwerfen. Kein UI-Kauf, kein angeblicher Erfolg vor eingetroffenem Teamzustand.

## Gestaltung

Fünf eigenständige Pfadbänder mit wiederverwendeter Originalillustration, aktueller Rangfortschrittsleiste, Profilfaktor, drei in kleinen Fenstern untereinander/bei verfügbarer Breite zu zweit bzw. dritt dargestellten Rangkarten. Tatsächliche Querabhängigkeiten explizit in jeder Rangkarten-Voraussetzung als erfüllt/fehlt (inklusive Rang des anderen Pfads). Echte Quote liefert Preis und exakten alten/angestrebten Faktor, auch für noch gesperrte spätere Ränge; schon erworbene Ränge zeigen ihren Rangfaktor und aktuellen Pfadwert ohne rückwärtsführenden Upgrade-Pfeil. Preis-/Faktorformatierung nutzt tatsächlichen Dezimalwert, Lokalisierung DE/EN, kennt negative/nichtfinite Werte als unbekannt. Keine fiktiven Dollarwährungen oder gemessenen Mehrleistungsschätzungen. Benannte Effekte sind *Profilfaktoren*, vollständige faktische Spielverbraucher gehören zum autoritativen Anschluss. Responsive Grid liest gemessene logische UI-Breite nach echter Layoutberechnung; fehlt sie, sichere einzelne Spalte.

## Prüfplan / Rest-Gates

`cargo test --locked e128_ui_`: (1) Mit echter Ledger-RoundSetup-Testfinanzierung und beiden eingefrorenen E113-Profilen alle 15 tatsächlichen ResearchState::quote vergleichen; echter Hostkauf, exakter Preis/Faktor, neue Quote nach Bestätigung. (2) Tatsächliche native UI-Build-Nodes: ungültige/gesperrte Button-Activate-Replays, echter Ready-Klick erzeugt einmal typisierten Intent und **kein** Geld-/Rangmutieren; danach tatsächlicher Backend-Hostkauf im Fixture, Requote, Pending-Korrelation, ungültiger InputMode/geschlossener Adapter, Epoch-Wechsel und late ack. (3) DE/EN tatsächliche UI-Text-/Button-/Grid-Entitäten, schmale/weite/fehlende Breite, fehlende Kampagne, vollständiger Original-Assetpfadcheck, tatsächliche Dezimal-Preisformatierung.

Tatsächlich zusätzlich ausgeführt: Originaltest e128_ui_width_and_exact_decimal_display mit den aus derselben Rust-Quelle isoliert übersetzten Spalten-/Dezimal-/Faktorfunktionen: 1/1 grün (0,00 s Lauf). Alle sechs referenzierten Original-Icons einzeln als reale Dateien im Worktree nachgewiesen; keine visuelle Renderfreigabe daraus abgeleitet. Zentral integrierte Rust-Tests, Main-/Menü-/Net-/Save-Adapter, produktiv wirksame Effekte, getrennte Spezialisierung im echten Spiel sowie tatsächliche native Sicht- und Controllerprüfung noch offen. Keine neu behauptete Render-/Systemabnahme oder fremde Dateiänderung.

## Produktiver Live-Anschluss E128 / E121 (nach R6)

- `UiPlugins` registriert `ResearchUiPlugin`; nur eine ausdrückliche eingefrorene Kampagne öffnet über das bestehende Pause-Feldbuch `Forschung / Research`. Legacy-Runden erhalten keine falsche Forschungsseite. Der echte Cozy-Feldbuchrahmen nutzt 1080 logische Pixel als Höchstbreite, mit Originalkunst und responsive Research-Grid. Fokus auf Ranknoten bleibt beim Wallet-Update erhalten, da Beträge separat in bestehende Textknoten aktualisiert werden. Knoten/Quoten, Antwort, tatsächliche Locale oder Grund der Sperre aktualisieren die Form; Tab-Fokus wird per WidgetKey erhalten. Zurück kehrt zur Pausenaktion zurück; Profilentfernung schließt die veraltete Seite.
- Der produktive E128-Sessionadapter besitzt die registrierte `ResearchPurchaseIntent`-Message und die `ResearchPurchaseOutcomes`, nicht das UI. Vor Aktivierung müssen aktiver Kampagnen-Snapshot, passende Regeln, Ledger, lokale Spielidentität und tatsächlich verfügbarer Adapter vorliegen; Gast benötigt bestehende Verbindung. Die UI-Einreichung ändert keinerlei Rang oder Guthaben. Eine offene Kaufabsicht bleibt bei temporärem Verbindungsverlust erhalten; falsche/alte Korrelation wird nie als Erfolg angezeigt. Bestätigung enthält nur tatsächliche Authority-Receipt mit Status und berechnetem Preis. Epoch-/Profilwechsel entfernt alte UI-Absichten. Geologischer Rohstoffertrag ist ausdrücklich als geplant gekennzeichnet, keine behauptete Live-Ertragssteigerung.
- `SessionMenuPlugin` konsumiert echte `ControllerFrame`-Pause/Back nur in passendem Kontext; Native Activate verbleibt ausschließlich beim bestehenden Controller-Plugin. D-Pad-Werteänderungen im fokussierten Settings-Wert nutzen bestehende MenuCommand-Pipeline (inklusive Apply/Cancel); Schulter-Scroll nutzt den vorhandenen berechneten Scrollbereich; Paste erzeugt nur den bestehenden fokussierten TextEdit. Shop/Map sowie Report behalten eigene Eingabehoheit. Die E181-Fortsetzung für eigene Capture/Confirm-Ansicht und persistente Profile bleibt separat.

### Neue ausführbare CPU-Regressionsprüfungen

- `cargo test --locked e128_live_research_actual_intent_host_receipt_and_modal_focus` öffnet tatsächliche native Session-UI, kontrolliert Legacy/Unerreichbarkeit, Sperren, Doppel-Aktivierung, unveränderte Wallet/Rang bis zur echten `local_ui` → `begin_tick` → `apply_actions` → `local_ui`-Authority-Kette, genaue Abbuchung, Receipt, stabile Fokus-Entität bei Wallet-Änderung, DE/EN, Back und Profilende.
- `cargo test --locked e121_controller_menu_actual_pad_pause_value_scroll_back_and_paste` speist echte Bevy `GamepadConnectionEvent`/`RawGamepadEvent` in den Controller-Adapter; prüft Öffnen/Schließen der Pause, einfacher D-Pad-Wertedge ohne Hold-Dopplung, Schulter-Scroll, Settings-Back mit Rollback und fokussierten Paste-Intent (ohne Zwischenablage auszulesen).
- Diese neuen integrierten CPU-Prüfungen sind im Worktree vorbereitet, nicht separat als bestanden behauptet. Zentraler Cargo-Lauf und tatsächlich sichtbare native Research-/Controller-Endabnahme bleiben gemeinsame Integrationsgates.


## E128 Forschungsjournal – gezielte UI-Veredelung (2026-12-27)

- Fünf echte, immer gleich angeordnete native Pfadwähler mit Original-Cozy-Art,
  bestätigten Rängen und dem tatsächlichen nächsten Rangzustand. Auswahl zieht
  nur den betreffenden Detailweg nach oben; alle fünf Wege und alle 15
  ursprünglichen exakten ResearchBuy-Entitäten bleiben erreichbar. Keine
  zweite Kaufaktion im Pfadwähler, kein Rang-/Ledger-/Netz-/Save-Schreibzugriff.
  Lokale Wahl gilt nur für die aktuelle Snapshot-Epoche. Die bestehende
  WidgetKey-Fokuswiederherstellung gilt auch für `research:path:<track>`.
- Echte Fortschrittszellen unterscheiden vorhandene Ränge, tatsächlich
  kaufbereiten nächsten Rang, ausstehenden Auftrag, Geldmangel und andere
  Sperren. Kein orangefarbener Kaufanreiz für eine unerfüllte Voraussetzung.
  Exaktes aktuelles vs. nächstes Profilangebot; weiter entfernte Ränge zeigen
  den künftigen Faktor ohne vorgetäuschten Sofortkauf. Querverbindungen bleiben
  die echten fehlenden/erfüllten Voraussetzungen aus derselben Quote.
- Bei Geldmangel sowohl exakter eingefrorener Rangpreis als auch aktueller
  Betrag, der tatsächlich fehlt. Die Zahl aktualisiert sich mit den schon
  bestätigten Ledger-/Page-Daten in derselben Textentität, wie die Wallet:
  kein erneuter Quote-Aufruf, kein Fokus-/Scroll-Neuaufbau durch die Zahl.
  Bereits bestätigte Ränge versprechen keine erneute Abbuchung; nur echte
  korrelierte Host-Quittung zeigt den tatsächlich abgebuchten Betrag.
- Prägnante DE/EN-Wirkungslabels und Hinweise entsprechend echten Main-
  Verbrauchern: Geologie-E101-V1 beeinflusst allein künftigen direkten Ertrag,
  keine rückwirkende Neubewertung. Maschinenbau bedeutet Kapazität und
  Arbeitsverbrauch, nicht automatisch Werkstatt, Teile oder Gratis-Tankfüllung.
  Roboter-Verlegefahrt garantiert keinen Zusatzabtrag; die separate Plasma-
  Wirkung wird nicht mit normaler Schmelzwärme gleichgesetzt.

Gezielte neue CPU-Pfade `e128_ui_path_picker_is_read_only_epoch_scoped_and_preserves_every_rank`
und `e128_ui_exact_needed_funds_and_actual_rank_progress_nodes`: native ECS-
Entitäten, DE/EN, gemessene logische schmale/weite Grid-Verträge, echte
Ledger-/Quote-Modelle, lokales Activate, keine Kaufmessage/Rangänderung,
Snapshotwechsel, tatsächliche Zustandsmarker, dynamische Defizitzahl in
bestehender Entität, identischer Fokus. Zusammen mit den bisherigen
`e128_ui_` und `e128_live_research_actual_intent_host_receipt_and_modal_focus`.
Rustfmt-Parser und Diff-Check hier erfolgreich; zentraler CPU-Lauf und echte
native Sichtprüfung noch offen. Keine visuelle Abnahme aus ECS-Test abgeleitet.

Native Sichtabnahme vorzugsweise reguläre markierte Review-Kampagne mit
realem E97/E101-Verdienst: Pause → Forschung. In 1280×720 und 3440×1440 (DE/EN)
Pfadwahl, Ränge, echte Querverbindungen, Geldmangel, kaufbereiten Rang und
korrelierte Quittung prüfen; per Maus, Tab/Enter, Controller. Kein Kauf
beim Pfadwechsel, unveränderte Wallet/Graph bei laufender Einnahme solange
die Quote unverändert bleibt. Alle Originalpfade/Icons weiterhin dieselben.
