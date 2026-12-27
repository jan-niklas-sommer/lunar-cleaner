# E191 – produktive Feldtasche: Lesbarkeit nach nativem Rim-Bild

**Arbeitsstand:** Basis `f3b24df`, bestätigter Slot 5 `E191-COZY-HUD-READABILITY`. Nur `src/ui/hud.rs` und dieser Teilbeleg. Kein Studio-, Bild-, Modell-, Laufzeitmanifest-, Kamera-, Spiel- oder Netzwerkumbau. Die eigentliche native Prüfung des neuen Stands erfolgt zentral; dieses Dokument setzt E191 nicht auf erledigt.

## Tatsächlich gesehenes Vorherbild

| 1280 × 720, identische echte Rim-Szene | Beleg |
|---|---|
| Vor Feldtaschen-Anschluss, `326bfc4` | [native Aufnahme](../review/e226/326bfc4/rim-painted.png), SHA256 `89B3F3022E523615966F2F2F13A9A76CE621185480C9F9333CDBD527C92B4C0B` |
| Neue aktive Feldtasche, `a494da9` | isolierter tatsächlicher Review `e226-cozy-hud-a494da9/rim.png`, SHA256 `E601BCAD6A90E3B23C62DC2A8E82A270697B83510856B05C933592560B6D7FD7` |

Die neue warme Feldtasche passt sichtbar besser zur Welt, lässt den zentralen Baum/Arbeitsrand frei und besitzt das richtige Retikel, dieselben realen Kontowerte, Progress/Scanner und Werkzeug. Bei 720p waren jedoch insbesondere `+0,00 in den letzten 10 s`, Volumen-Einkommensaufschlüsselung, Fertigmarke und Preis dünn/klein; die vier echten Funksatzzeilen (`Erster Kauf bereit … Homebase … M Karte`) lagen eng zusammen. Unter ihnen ist eine sichtbare ISO-Streifen-/Stichverzerrung im Radio längs der Bilddehnung, kein hypothetischer Fehler. Die alte Darstellung war typografisch stärker, aber zu dunkel und großflächig; wir behalten die neue freigegebene Gestaltung statt zum alten Dashboard zurückzugehen.

## Gezielte Änderung

- Vorherige 12/13/14-px Nebenwerte: jetzt mindestens **14 logische px** für alle 27 fachlichen Werte, eigentliche Ziel-/Abtrags-/Fortschrittswerte 16, Ziel-/Werkzeugtitel 16–17 mit bestehendem Fira-Bold-`Heading`, Teamkasse 26 bold (vorher 23 regulär), Geschwindigkeit 30. Statische Rubriken 13 statt 12, keine neue Font-Datei. Geprüfte gemeinsame Fontrollen aus `theme` bleiben. Ruhige dunkle Sekundärtinte `#2C473F` statt `#425A51`: berechnetes Token-Kontrastverhältnis gegen Papier 9,01 statt 6,66. Heller Minttext für dunkle Stoffrubriken; gegen den hellsten nominellen Linen-Gradient `#467773` aus der gelieferten Radio-SVG mindestens 4,5. Dies sind **Farbtoken-Kontraste**, keine vorweggenommenen Pixel-/Lesetests des neuen Builds.
- Das echte Einkommen bleibt vollständig: Direkt auf eigener Zeile, Automatikrest und Bonus darunter. Kein Betrag oder fachliches Label abgeschnitten/abgeleitet. `TextLayout::WordOrCharacter` plus `min_width=0` erlaubt lange deutsche Komposita/englische Beschriftungen auch in den bestehenden Status-Icon-Zeilen. Feste Typografie bleibt von der echten Nutzer-`UiScale` skaliert, nicht bei kleinen Fenstern unlesbar weggeschrumpft.
- Funkhinweise größer (16 statt 14), mit eigenem 1,28-fachen Zeilenabstand und begrenzt breiterem Feld (bis 318 statt 270 logische px). Die andere linke Werkzeugkarte, der Scanner, Balken und Geldkarten behalten 270/228px. Der Funkzettel nimmt nur Raum, der bei üblichen Ansichten mindestens 180 logische px zwischen den seitlichen Docks lässt. Auf 720p und kurzen logischen Zielen bleibt die echte vorhandene Zielzettel-Umsortierung (<620); leere Randflächen von Tasche/Papier/Funk/Instrument werden enger statt Schrift zu verkleinern. Notice-Breite nutzt den neuen seitlichen Sicherheitsabstand. Winzige Fenster können nicht gleichzeitig beliebig lange Volltexte und freie Welt garantieren; keine Kürzungs-/Verstecktricks. Echte 720p/DPI/UiScale-Abnahme folgt unten.
- Radiobild `radio.png` hatte eine vertikale Mitte von nur sechs Quellpixeln, die den unteren gestickten Strich traf. Neue Mitte umfasst 61 Quellpixel (`top31,bottom34` bei 126), der gesamte untere Stick-/Kantenbereich liegt im fixen Slice, nicht in der extrem gedehnten Zeile. Tasche/Instrument ebenfalls breitere Innenzone, Außen- und lower-seam-Inset erhalten; **alle acht** ursprünglichen freigegebenen PNG-Pfade unverändert, keine künstliche Grafik. Konkrete native Zielprüfung: keine Lichtstreifen unter den Funkglyphen.
- Ausschließlich Darstellung: `collect`, `reset`, Scanner-Lese-/Epoch-Regeln, Freischaltstufe/Preis/Quittung, `tool_price_text`, `tool_fill_fraction`, exakte Balken-/Abschlussmarke, `refresh_nodes`, WorldHudRoot/ToastList/Retikel und deren Sicht-/Input-Gates unverändert. Kein zweiter HUD-Owner, kein weiterer Toast-Verbrauch, keine zusätzlichen Produkt-/Wetter-/Funkdaten.

## Prüfung und Rest-Gate

Neue echte ECS-Regressionen `cozy_readability_actual_semantic_typography_wrap_and_contrast` (alle 27 semantischen Textknoten, tatsächliche Fontrolle/-größe/-farbe, Unicode-Wrap, Hint-LineHeight, Slice-Vertrag), `cozy_readability_actual_adapted_docks_keep_full_long_values_and_center_space` (echte `spawn_hud`-/`adapt_compact_hud`-Systeme, echte `WindowResolution`, 1280×720/DPI1, UiScale 1/1,3; 1280×720/DPI1,5; 2560×1080 und 3440×1440/UiScale1,3; durchgehend identische vollständige lange DE/EN-Stresstexte, korrekter Tool-Dock, Hint-/Notice-Bounds und Instrumenthöhe). Keine Mock-Bilder, kein behaupteter tatsächlicher Pixel-Textumbruch allein aus ECS-Layout. Vorliegende 27/19-Eindeutigkeits-, Gate-/Toast-/E232-Kaufparitäts-/Scanner-Tests werden weiter ausgeführt.

```
cargo test --locked --offline --bin eisplanet ui::hud:: -- --nocapture
```

**Noch ausstehend:** zentrale CPU-Ausführung und nativer A/B-Blick auf dieselbe tatsächliche Rim-Szene (`a494da9` als Vorher), bei 720p echte Volltextwerte, Schriften/Funk (keine gestreckten Stickstreifen), echter Fortschritt/Retikel/Glütchen; anschließend möglichst in ohnehin geplanter kombinierter Prüfung UiScale1,3/kurze und Ultrawide-Ansicht mit den langen echten Scanner-/Fahrzeug-/Hinweiswerten, Foto/Shop/Pause sowie Host/Gast/Rejoin. Ergebnis und echte PNG-Hash-/Logpfade nachtragen. Kein separater Performance-GPU-Dauerlauf und kein voreiliger E191-Abschluss.
