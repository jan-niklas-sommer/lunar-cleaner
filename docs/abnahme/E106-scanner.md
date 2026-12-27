# E106 – Scanner, Werkzeugwirkung und Erlösanzeige: technische und erste Sichtabnahme

## Nachgewiesene integrierte Technik

`e112-test-2110.log`, integrierter Stand nach `1027768`, lokaler Windows-Spielbuild: **279 bestanden, 0 fehlgeschlagen, 7 ignoriert**, Lauf 5,41 s. Unter anderem tatsächlich bestanden:

- `ui::ice_scanner::tests::actual_thin_snow_over_generated_crystal_and_active_material_switch`: echte E96-Seed-42-Säule, 1 mm Schnee über tieferen Kristallschichten; nach kontrollierter Testzustandsänderung ist Kristall aktiv. Tarif und Wirkung aus eingefrorenem Profil. Stufe 1 liefert nur aktive Materialsorte, Stufe 2 Resttiefe, Stufe 3 Schichtliste, Stufe 4 lokale Materialstichproben. Stufe 4 hat keine globale Karte; Stufe 5 vergleicht alle 288 globalen Stichproben gegen tatsächliche verbleibende Säulen. Kein kompletter Feinzellenscan.
- `ui::ice_scanner::tests::local_aim_and_nearby_cache_refresh_on_unlock_epoch_geometry_and_sky`: 120 statische Bilder mit nur einem physischen Strahl und einem 25er-Nahprobensatz; Freischalt-, Werkzeug- und Snapshotwechsel invalidieren sofort. Beim Himmelsschwenk verschwindet das alte Ziel. Geometriewechsel nach echter E97/E101-Atembuchung wird erneut abgefragt.
- `ui::ice_scanner::tests::scanner_unlocks_require_contiguous_team_levels`; `shop::scanner_purchase_tests::actual_guest_team_scanner_buy_contiguous_duplicate_and_legacy_gates`: tatsächliches Host-Kaufsystem mit Gastaktion, korrekte Kontobelastung, keine doppelte Abbuchung, kein Stufensprung, kein Scannerkauf in Altwelten. Dieser Test allein ist **kein Echt-WebSocket-Beleg**.
- `save::tests::v4_scanner_unlocks_survive_and_gapped_legacy_inventory_is_rejected`: V4-Bestand überlebt Laden, lückenhafter/alter falscher Scannerbestand wird abgelehnt.
- `ui::hud::volume_display_tests::cubic_quantity_and_thin_depth_do_not_round_first_breath_to_zero`; `downgraded_scanner_display_cannot_print_cached_deep_information`: cm³/L/m³ statt vorzeitig gerundetem 0,000 m³; mm/cm/m für Tiefe, keine tieferen Daten aus altem Cache. Altwelt-Flächeneinheiten bleiben eigener Pfad.

## Tatsächlich gesehenes Spielbild

Native isolierte Seed-42 Volumen-Trench-Aufnahme `e105-native-e233d5c-shader27fb9f0/volume-trench/view.png`, in der integrierten Dokumentation [Scanner 4](../review/e105/scanner-four-receipt.png). Die Szenenvorbereitung hat mit tatsächlichem E97/E101-Treffer und Ledger (beschleunigtes Prüfangebot, keine normale Spielfortschrittszeit) **668,605411 m³** abgetragen, **23.470,316863** verdient und 14.800 für die drei echten Outbox-Käufe ausgegeben. Teamkonto **8.670,316863**. Kein Feld abgeschlossen; Direkt/Automatikrest/Bonus getrennt sichtbar, letzteres in diesem Bild 0. Das tatsächliche Zielfeld 642 weist 1,84 % Abtrag aus. Stufe 4 zeigt echte Resttiefe **5,412 m**, Schnee 155 mm, Eis 945 mm, Gletschereis 3,390 m, Schwarzeis 679 mm und Kristalleis 243 mm; Adern aus den 25 lesbaren Nahproben. Der PNG-IHDR bestätigt 1280×720 (SHA-256 66B1A9C02E12A5231EF313D973F8F5B23054014583B9B8DFD8A71387B68716D5). Das Panel der Stufe 4 passt in der tatsächlichen 720p-Szene; übrige Stufen und Ultrawide ausstehend.

Normaler [erster Werkzeugkauf](../review/e105/first-purchase.png) derselben Build-Reihe ohne Beschleunigung oder Testgeld: Native Solo-Aktion, Laufweg, Blick, Atem, Shop-Fokus/Enter. Käuferquittung und Ausrüstungsstatus sichtbar; Log `first tool purchase confirmed from normal income 36.368s ledger=0.00225`, kompletter Review 38,454 s/2640 Bilder. Auf diesem Bild liegt eine zusätzliche globale Freischaltmeldung über dem Teamkonto. Eng korrigiert in `9dcc97c`: während des Vollbildshops wird die Toast-Liste zurückgestellt, ihre Lebensdauer angehalten und beim Schließen fortgesetzt. Die eigene Kaufquittung und der gemeinsame Warenbestand im Shop bleiben sichtbar. Aktueller Screenshot nach Korrektur folgt.

## Offene Sicht-/Interaktionsfälle – reproduzierbarer Review

`src/review_scanner.rs` (isolierter Review-Hook, erst beim ausdrücklich angeforderten neuen PNG-Pfad installiert) ergänzt die fehlenden Szenen. Kein Inventar-, Wallet- oder direkter DepthStore-Schreibzugriff: vorbereitet wird ausschließlich durch echte Wärmebuchung, berechnet aus quantisierter Materialschicht und realem E97-Raster; beschleunigte Prüfangebote klar im Log. Der schwache Atemtest sendet normale Outbox-Aktionen an den Host und verlangt mindestens einen wirklichen thermischen Hit sowie unveränderte Masse und Einnahmen. Für Gastkauf wird in einem realen lokalen Zweiprozess-Test ein Scanner aus tatsächlich erworbenem Teamgeld vom Guest gekauft, nicht aus synthetischem Gast-Inbox. Map-Tests senden M/V als native KeyboardInput-Nachrichten; globale Stichprobe wird nur nach tatsächlichen Käufen der Stufen 2–5 berechnet.

| Reviewfall | Erwarteter überprüfbarer Nachweis (noch ausstehend zum Commit) |
|---|---|
| `scanner:hidden` | `--volume --solo`, kontrollierter 1-mm-Schnee über Kristall; Stufe 1 verrät keine Schichten/Adern/Tiefe |
| `scanner:thin` | Gleiches echtes Materialprofil, nach realen Stufe-2-/Stufe-3-Käufen sichtbar 1 mm Schnee und tiefere Schichten |
| `scanner:weak` | Echter Kristall nach thermischem Abtrag; Atem wirkungslos, normale reale Treffer ohne neue Masse/Erlös, Werkzeugwechselhinweis |
| `scanner:locked-map` | Stufe 1, M/V – Fortschrittskarte ohne Vorkommensdaten |
| `scanner:map` | Stufe 5 nach realen Käufen aus beschleunigt real verdientem Geld, M/V – echte 288 globale Stichproben, Vorkommenskarte/ausgewählte Sorte |
| `scanner:legacy` | `--solo` ohne Volumen, m²-/Flächenanzeige, keine Volumendaten |
| `scanner:host` + `scanner:guest` | Zwei echte lokale Bevy-Prozesse, Gast-Outbox-Kauf und identische Stufe/Konto, Host-Receipt dem Gast zugeordnet; Wiedereinstieg separat E103 |

Die verbleibende Sichtprüfung ist nicht durch einen Testname ersetzt. Ticketstatus bleibt offen bis die relevanten tatsächlich überprüften Szenen vorliegen. Kein persönliches Freigabewarten und keine erfundene 2-PC-Abnahme.

## Weitere integrierte Qualitätssicherung (27.12.2026)

Aktueller integrierter `e112-winding-retest.log`: **317 bestanden, 0 fehlgeschlagen, 8 ignoriert**, 5,42 s. Die zwei zusätzlichen E106-Prüfungen haben tatsächlich bestanden:

- `planet::scanner_review::tests::native_scanner_plan_real_uniform_cut_and_ineffective_breath_preflight` verwendet dieselbe reale Seed-42-Feldwahl, denselben geprüften E97-Rasterkreis und dieselbe thermische Festkomma-Angebotsberechnung wie der native Review-Hook. Echte E101-Receipts für exakt 1 mm Schnee über generiertem Kristall bzw. tatsächlich freigelegtem Kristall. Der reale Atem-Impuls auf dem erzeugten Kristall ist vollständig blockiert; kein neuer Abtrag, keine neue Auszahlung. CPU-Vorabprüfung, noch kein Input-/Rendererbeleg.
- `ui::ice_scanner::tests::scanner_uses_vehicle_heat_not_holstered_hand_tool_and_transport_has_no_heat`: Sitzwechsel übernimmt sofort das echte Gas-/Plasma-Maschinenprofil, nicht länger den holsterten Atem. Unimog/Hovercraft/Raumschiff lesen ihre eingefrorene Wirkungsgradfamilie; G-Klasse/Cessna als reine Transportmittel zeigen keinen erfundenen Wärme-Wirkungsgrad. Rückkehr zu Fuß übernimmt unmittelbar das Handwerkzeug, keine tieferen Daten bei Stufe 1. Korrektur `e3b572c`, integrierter Commit `0e113a7`. Tatsächliche Cockpit-Sichtprüfung im nächsten E109-Nativlauf empfohlen.

Der E106-Nativ-Review ergänzt eine explizite Rückmeldung des **tatsächlich umgeschalteten Kartenglobus**, `map_overlay=Some((false, 0))` vor Freischaltung und `Some((true, 288))` nach echtem Stufe-5-Kauf und nativer V-Taste. Ein reiner Tastendruck oder ein separat erfolgreiches Generator-Sampling reicht nicht zum Bestehen. Das isolierte Prüfskript wertet außerdem aus dem eingefrorenen TOML Anfangskonto minus Atempreis, alle Scannerpreise, tatsächliche Quittungen/Abtrag, PNG-IHDR und SHA-256 aus. Keine GPU-Ergebnisse hinzugefügt, solange der native Ablauf noch nicht lief.
