# E191 – produktive Feldtasche: Lesbarkeit nach nativem Rim-Bild

**Arbeitsstand:** Ursprung `f3b24df`, nach tatsächlicher Layout-Regression korrigiert auf bestätigtem Main `7e9197e`, bestätigter Slot 5 `E191-COZY-HUD-READABILITY`. Nur `src/ui/hud.rs` und dieser Teilbeleg. Kein Studio-, Bild-, Modell-, Laufzeitmanifest-, Kamera-, Spiel- oder Netzwerkumbau. Die eigentliche native Prüfung des neuen Stands erfolgt zentral; dieses Dokument setzt E191 nicht auf erledigt.

## Tatsächlich gesehenes Vorherbild

| 1280 × 720, identische echte Rim-Szene | Beleg |
|---|---|
| Vor Feldtaschen-Anschluss, `326bfc4` | [native Aufnahme](../review/e226/326bfc4/rim-painted.png), SHA256 `89B3F3022E523615966F2F2F13A9A76CE621185480C9F9333CDBD527C92B4C0B` |
| Neue aktive Feldtasche, `a494da9` | [native Aufnahme](../review/e226/a494da9/rim-painted-cozy-hud.png), SHA256 `E601BCAD6A90E3B23C62DC2A8E82A270697B83510856B05C933592560B6D7FD7` |
| Fehlgeschlagene erste Lesbarkeitsiteration, `e3b4204` | isolierter tatsächlicher Review `e226-cozy-hud-e3b4204/rim.png`, SHA256 `6764A71DBA1DC6C8335057347A35C516B5339AC706282CD88C79CFAFF161CAC2` |

Die neue warme Feldtasche passt sichtbar besser zur Welt, lässt den zentralen Baum/Arbeitsrand frei und besitzt das richtige Retikel, dieselben realen Kontowerte, Progress/Scanner und Werkzeug. Bei 720p waren jedoch insbesondere `+0,00 in den letzten 10 s`, Volumen-Einkommensaufschlüsselung, Fertigmarke und Preis dünn/klein; die vier echten Funksatzzeilen (`Erster Kauf bereit … Homebase … M Karte`) lagen eng zusammen. Unter ihnen ist eine sichtbare ISO-Streifen-/Stichverzerrung im Radio längs der Bilddehnung, kein hypothetischer Fehler. Die alte Darstellung war typografisch stärker, aber zu dunkel und großflächig; wir behalten die neue freigegebene Gestaltung statt zum alten Dashboard zurückzugehen.

Die native Lesbarkeitsiteration `e3b4204` wurde ausdrücklich **abgelehnt**. In der vorliegenden, selbst gesehenen 1280×720-Aufnahme sind `TEAMKASSE` nahezu buchstabenweise, `PLANET / FREIGELEGT` paarweise und `Zielfeld 33` spaltenweise gewrappt; Kasse und Papierzettel werden dadurch extrem hoch und überdecken den linken unteren Funk-/Werkzeugdock. Die ursprüngliche native `a494da9`-Aufnahme zeigt dagegen alle drei Zeilen horizontal. Der neue Funkzettel ist tatsächlich besser lesbar und hat keine alten langgezogenen vertikalen Stichstreifen mehr; deshalb diese gezielte Verbesserung nicht zurückrollen. Fehlerursache im eigenen Diff: `WordOrCharacter` mit `min_width=0` wurde undifferenziert auch auf die Auto-Breiten der verschachtelten Status-Icon-Flexzeilen angewandt. Bevy darf dann eine schmale Intrinsic-Spalte vorsehen und umbrechen. Eine bloße Rücknahme der höheren Schrift oder eine Screenshot-Gate-Änderung würde die Ursache nicht lösen.

## Gezielte Änderung

- Vorherige 12/13/14-px Nebenwerte: jetzt mindestens **14 logische px** für alle 27 fachlichen Werte, eigentliche Ziel-/Abtrags-/Fortschrittswerte 16, Ziel-/Werkzeugtitel 16–17 mit bestehendem Fira-Bold-`Heading`, Teamkasse 26 bold (vorher 23 regulär), Geschwindigkeit 30. Statische Rubriken 13 statt 12, keine neue Font-Datei. Geprüfte gemeinsame Fontrollen aus `theme` bleiben. Ruhige dunkle Sekundärtinte `#2C473F` statt `#425A51`: berechnetes Token-Kontrastverhältnis gegen Papier 9,01 statt 6,66. Heller Minttext für dunkle Stoffrubriken; gegen den hellsten nominellen Linen-Gradient `#467773` aus der gelieferten Radio-SVG mindestens 4,5. Dies sind **Farbtoken-Kontraste**, keine vorweggenommenen Pixel-/Lesetests des neuen Builds.
- Das echte Einkommen bleibt vollständig: Direkt auf eigener Zeile, Automatikrest und Bonus darunter. Kein Betrag oder fachliches Label abgeschnitten/abgeleitet. Nur echte Fließtexte wie Funk, Scanner, Einkommensaufschlüsselung und weiterer Bannertext dürfen `WordOrCharacter` verwenden. Kurze Rubriken und Zielname erhalten `NoWrap`, übrige Werte `WordBoundary` wie die funktionierende alte standardmäßige Umbruchwahl; explizite Zeilenumbrüche bleiben erlaubt. Tatsächliche Status-Icon-Textbreiten gegen die unveränderten 270px Kartengrößen und horizontalen Insets fest reserviert: Kasse 155px, Planet 205px, Zielfeld 203px, Werkzeugpreis 205px, Fahrzeugenergie 203px. Jeweils `width=min_width=max_width`, `flex_shrink=0`, zuzüglich bisheriges 16/18px Icon + 7px Gap ergibt exakt verfügbare Karteninnenbreite (178/228px). Wenn die explizite Review-Option Icons abschaltet, steht stattdessen die gesamte Innenbreite zur Verfügung. Selbst leere dynamische Starttexte können nicht auf Null oder eine Buchstabenbreite kollabieren. Kurze Titel skalieren weiterhin mit der tatsächlichen UiScale; kein Abkürzen/Verstecken von Kontostand oder Scanner. Feste Typografie bleibt von der echten Nutzer-`UiScale` skaliert, nicht bei kleinen Fenstern unlesbar weggeschrumpft.
- Funkhinweise größer (16 statt 14), mit eigenem 1,28-fachen Zeilenabstand und begrenzt breiterem Feld (bis 318 statt 270 logische px). Die andere linke Werkzeugkarte, der Scanner, Balken und Geldkarten behalten 270/228px. Der Funkzettel nimmt nur Raum, der bei üblichen Ansichten mindestens 180 logische px zwischen den seitlichen Docks lässt. Auf 720p und kurzen logischen Zielen bleibt die echte vorhandene Zielzettel-Umsortierung (<620); leere Randflächen von Tasche/Papier/Funk/Instrument werden enger statt Schrift zu verkleinern. Notice-Breite nutzt den neuen seitlichen Sicherheitsabstand. Winzige Fenster können nicht gleichzeitig beliebig lange Volltexte und freie Welt garantieren; keine Kürzungs-/Verstecktricks. Echte 720p/DPI/UiScale-Abnahme folgt unten.
- Radiobild `radio.png` hatte eine vertikale Mitte von nur sechs Quellpixeln, die den unteren gestickten Strich traf. Neue Mitte umfasst 61 Quellpixel (`top31,bottom34` bei 126), der gesamte untere Stick-/Kantenbereich liegt im fixen Slice, nicht in der extrem gedehnten Zeile. Tasche/Instrument ebenfalls breitere Innenzone, Außen- und lower-seam-Inset erhalten; **alle acht** ursprünglichen freigegebenen PNG-Pfade unverändert, keine künstliche Grafik. Konkrete native Zielprüfung: keine Lichtstreifen unter den Funkglyphen.
- Ausschließlich Darstellung: `collect`, `reset`, Scanner-Lese-/Epoch-Regeln, Freischaltstufe/Preis/Quittung, `tool_price_text`, `tool_fill_fraction`, exakte Balken-/Abschlussmarke, `refresh_nodes`, WorldHudRoot/ToastList/Retikel und deren Sicht-/Input-Gates unverändert. Kein zweiter HUD-Owner, kein weiterer Toast-Verbrauch, keine zusätzlichen Produkt-/Wetter-/Funkdaten.

## Prüfung und Rest-Gate

Neue echte ECS-Regressionen `cozy_readability_actual_semantic_typography_wrap_and_contrast` (alle 27 semantischen Textknoten, tatsächliche Fontrolle/-größe/-farbe, absichtlich unterschiedliche Umbruchregeln, Hint-LineHeight, Slice-Vertrag), `cozy_readability_icon_rows_have_real_nonshrinking_horizontal_text_lanes` (alle fünf echten gespawnten Icon-Zeilen inklusive leerer dynamischer Starttexte, explizite bekannte Breiten und min/max, festes 16/18px Icon, horizontaler 7px Gap, `NoWrap` für kurze Rubriken/Zielname, keine Zeichenumbrüche bei Preis/Energie), `cozy_readability_actual_adapted_docks_keep_full_long_values_and_center_space` (echte `spawn_hud`-/`adapt_compact_hud`-Systeme, echte `WindowResolution`, 1280×720/DPI1, UiScale 1/1,3; 1280×720/DPI1,5; 2560×1080 und 3440×1440/UiScale1,3; durchgehend identische vollständige lange DE/EN-Stresstexte, korrekter Tool-Dock, Hint-/Notice-Bounds und Instrumenthöhe). Keine Mock-Bilder, kein behaupteter tatsächlicher Pixel-Textumbruch allein aus ECS-Layout. Vorliegende 27/19-Eindeutigkeits-, Gate-/Toast-/E232-Kaufparitäts-/Scanner-Tests werden weiter ausgeführt.

```
cargo test --locked --offline --bin eisplanet ui::hud:: -- --nocapture
```

**Noch ausstehend:** zentrale CPU-Ausführung und erneuter nativer A/B-Blick auf dieselbe tatsächliche Rim-Szene (`a494da9` als funktionierendes Vorher, `e3b4204` als abgelehnte Regression), bei 720p horizontale vollständig lesbare Rubriken/Ziel und kein Überlappen der Docks, echte Volltextwerte, Schriften/Funk (verbesserter Funkstich bleibt), echter Fortschritt/Retikel/Glütchen; anschließend möglichst in ohnehin geplanter kombinierter Prüfung UiScale1,3/kurze und Ultrawide-Ansicht mit den langen echten Scanner-/Fahrzeug-/Hinweiswerten, Foto/Shop/Pause sowie Host/Gast/Rejoin. Ergebnis und echte PNG-Hash-/Logpfade nachtragen. Kein separater Performance-GPU-Dauerlauf und kein voreiliger E191-Abschluss.

### Reale korrigierte HUD-Teilabnahme 4384a40
589/0/13 CPU, tatsächliche Row-Lane-Regression 1/1. Echte identische
Rim-Szene 1280x720, frame900, Exit0, 360.152527 m3 Abtrag. Jetzt
TEAMKASSE/PLANET/Zielfeld horizontal, keine Überdeckung oder verzerrte
Karten; klare stärkere Schrift und vollständiger Funktext.
[Originalbild und Szenenbeleg](../review/e226/4384a40/README.md).
Vorher verworfenes e3b4204 nicht als positiv gewertet. Native Fahrzeug-
HUD/Coop/Ultrawide weiterhin offen.


## Allgemeines Lauf-HUD und echter Einstieg nach R30b

**Vorher:** Original `e227-native-1c8cd139-r30b-thin/thin.png` (1280×720,
R30b, unverändert angesehen): Teamkonto 20.762,52, tatsächlicher Abtrag
714,47 m³, kein vollständig abgeschlossenes Feld. Trotzdem blieb der lange
„Erster Einsatz“-Text zusammen mit derselben Rampeninformation dauerhaft im
Funkgerät. Die Wallet-Zeile brach beim letzten `s` um. Kein Fehler der
bestätigten Progression, aber ein überflüssiger Einstiegsoverlay nach bereits
geleisteter Arbeit. Ziel ist weniger Blockade des Blicks auf Eis und Welt,
nicht ein weiterer HUD-Skin.

- E82: erster Rampen-/Schmelzhinweis nur solange tatsächlicher anfänglicher
  Flächen- oder Volumenabtrag null ist und nur das Startwerkzeug erworben ist;
  nicht erst beim ersten vollständigen Feld. Kein persistentes Tutorialflag,
  kein Geld-/Zeitindikator als Ersatz für physisch bestätigte Arbeit. Echter
  Werkbankkontakt bleibt auch bei abgeschalteter Einstiegshilfe bedienbar.
  Nach der ersten Arbeit nur die knappe nützliche Stations-/Rampeninfo; beim
  Gast fehlt bei ungültiger/fehlender lokaler Verbindung der alte verwaiste
  Hinweis. Normale Homebase-Richtung, Entfernung und reale Koop-/Sicherheitssätze
  bleiben im vorhandenen HUD.
- E84: nur die aktuell erforderliche echte Aktion zeigen. Der exakt schon
  kaufbare nächste Rang/Toolpreis steht im bestehenden Preisanhänger; kein
  zweites „Erster Kauf bereit“-Tutorial im Funkgerät. Zum Ausrüsten nur bis
  tatsächlich ausgewählt, Materialwirkung/echte bestätigte Abtragsrate bleiben
  die Grundlage der knappen Hinweise; bei nutzlosem Treffer oder freiem Boden
  explizite Hilfestellung. Keine falsche Kaufmöglichkeit durch eigenen
  Kontovergleich: dieselbe Ledger-Affordability wie Shop/Host.
- E191: kürzere unveränderte Wallet-Summe pro realem 10s-Fenster, klare
  Feldfortschrittsrubrik in Volumenwelten, vollständige exakte getrennte
  Direkt-/Automatikrest-/Bonusbeträge (auch wenn 0), Abtrag, Felder, nächster
  Bonus und Ziel-/Scannerinformation bleiben. Kein doppeltes „Werkzeug:“ im
  bereits beschrifteten Instrument. Nächster Werkzeugpreis/Shop-Glyph nutzt
  tatsächlichen gewählten Eingabeadapter (inklusive Controller-Rebind).
- Vorhandene Einstellung „Einstiegshinweise“ blendet nur die optionalen
  Kauf-/allgemeinen Walk-Controller-Hilfen aus und wieder ein. Keine Änderung
  an eigentlichem Konto, Werkbankaktion, echten Kontextwarnungen, Zielmarke,
  ausgewähltem Werkzeug, Foto/Map/Shop-Hide, Fahrzeug-/Cockpitdarstellung oder
  Original-Cozy-Art. Funkgerät kann bei kurzen Texten auf 64px Höhe schrumpfen,
  bei benötigtem Volltext wächst es wie vorher.

CPU-Quellen: `e82_station_hint_collapses_after_actual_partial_volume_before_field_completion`
(erzeugtes Seed-42-Volumen, echtes vorhandenes Starter-Budget/E97/E101,
positiver bestätigter Abtrag ohne ganzes Feld, tatsächlicher HomeIntro-
Systemlauf, Werkbank bei Hilfen aus), `cozy_walk_hud_optional_purchase_tip_can_be_restored_without_hiding_actual_instruments`
(tatsächliche HUD-ECS-Knoten und Präferenz aus/ein), erweiterte
`e121_hud_actual_active_device_hints_follow_rebound_buttons_and_disconnect`
(optional generische Controller-Anzeige aus, echter Kontext und korrektes
Controller-Symbol bleiben). Alle bestehenden E106-/E121-/Cozy-HUD-Prüfungen
bleiben bindend. Rustfmt-Parser und Diff geprüft, zentraler CPU-Lauf offen.

Native Nachaufnahme bevorzugt in ohnehin geplanter E227-Weltprobe: exakt
vergleichbarer Thin-/Rim-Shot (1280×720 und ein vorhandener Ultrawide-Pfad),
kein manipulierter Screenshot. Zusätzlich frischer Start vor dem ersten
Abtrag und nach realem ersten Einkauf; Hilfen aus/an und echte Werkbankaktion,
langes DE/EN, Controller, tatsächliche Konto-/Zielfeldwerte. Nicht als neue
visuelle Pixel-Abnahme ausgegeben, bevor diese echten Bilder vorliegen.
