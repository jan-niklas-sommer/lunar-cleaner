# E191 – produktive Cozy-Home-Readiness aus lokalen Glyphen und Buttonfarben

**Diagnose-/QA-Gate, keine Sichtabnahme.** Basis `204b0e3`, das vom Koordinator archivierte [echte native aafa60f-A/B der Readiness](../review/e191/aafa60f/README.md) (nicht zwei verschiedene Spielzustände). In diesem Feature ausschließlich `src/e191_local_review.rs` und dieser Beleg. Kein Asset-/Studio-/UI-Layout-/Menüproduktions-, Runner- oder Guard-Umbau. Keine neuen Spielstarts, GPU oder Cargo in diesem Auftrag. Der Header-/Glütchen-Überlappungs- und Lesbarkeitsfix der produktiven Menü-UI ist unabhängig beim zuständigen Menü-Agenten.

## Tatsächlich gesehen: zwei unterschiedliche Fehlerszenen im selben Lauf

1280×720, native EXE [aafa60f](../review/e191/aafa60f/README.md), SHA `906F2D970E004694443CE1D38D21B71F997091AEEF632CCB33CCE614DA164ADC`. Der alte Studio-Home-Body-Gate verlangte auf `[80,255,500,610]` mindestens 1,5 % Ink; die reale spätere Core-Action-Layoutvariante hat dort nur ca. 0,661 %. Die tatsächlichen [sanitisierten Gate-Zeilen](../review/e191/aafa60f/capture-gate.log) melden in **beiden** Fällen `semantic_match=true`. Beide Originalbilder wurden vollständig angesehen und ausschließlich lesend mit System.Drawing RGB ausgewertet:

| Original (unverändert) | Beobachtung |
|---|---|
| [01](../review/e191/aafa60f/rejected-main-de-01.png), SHA `5D056632AC098FDEF4128C05841391976509EA14517A428C5ED2762E8CB822A1` | Titel, Glütchen und Action-Text sichtbar, aber **Buttons noch ohne farbige Artwork-Flächen**, Welthintergrund nicht gerendert. Auf keinen Fall als positives Readback akzeptieren, auch wenn Texte semantisch vorhanden sind. |
| [05](../review/e191/aafa60f/rejected-main-de-05.png), SHA `63A044B1C494D189CAA945A54B48551271E3C79F29E4B5F1C91CA237FCBEC0B3` | Reale gerenderte Home-Welt und vollständige amber/mint Action-Buttonflächen. Titel wird sichtbar teilweise von Glütchen verdeckt, die dünnen Action-Texte verbesserungsbedürftig. Positives **Pixel-Readiness-Diagnosebeispiel** trotz dieser separaten echten Qualitätsmängel; keinesfalls Freigabe des alten Bildes. |

Die neue Kalibrierung betrachtet nicht beliebige dunkle Pixel im gesamten Papier; geprüft werden je einzeln die echten erwarteten lokalen Beschriftungen `EISPLANET`, `Solo spielen`/`Play solo`, `Runde hosten`/`Host a game`, `Einladung einlösen`/`Join by invitation` mit ihrer tatsächlichen Quad-Geometrie. Der zuständige Menü-Agent hat lokale Padding-Korrektur (70/58 px statt am falschen Elternviewport bemessen), Inhalt ca. x88..512 und 18 px Fira Sans Bold mit dem vorhandenen dunklen Ink angekündigt. Die tatsächlichen Action-Y-Positionen ändern sich deshalb. Produktionscode hält **keine alten festen Action-Zeilenpositionen fest**.

## Lokalisierte gemessene Farbproofs und Grenzen

Die folgenden lockeren alten Diagnose-Rechtecke (`[links,oben,rechts exklusiv,unten exklusiv]`) um echte Titel-/Textpixel wurden nur für die Regression gegen alte Original-PNGs visuell identifiziert. Alle Pixel, nicht jedes zweite: feine antialiasierte Glyphen sind mit 2-px-Raster phasenempfindlich. Im laufenden Spiel kommen die engeren ROIs aus tatsächlicher aktueller Textgeometrie (nächster Abschnitt).

| Diagnose-ROI | Original 01 – Paper / Ink / Tint | Original 05 – Paper / Ink / Tint |
|---|---:|---:|
| Titel `[182,98,400,141]` | .558140 / .290591 / .005334 | .554939 / .288457 / .005974 |
| Solo `[232,253,346,290]` | .884305 / .006875 / .000000 | .011854 / .006875 (29 Pixel) / .850403 |
| Host `[201,338,328,375]` | .877208 / .011917 / .001064 | .000000 / .020643 (97 Pixel) / .882103 |
| Join `[201,393,366,431]` | .867624 / .013557 / .000797 | .000000 / .016906 (106 Pixel) / .864115 |

Breite bestehende Header-Paper 05 .873048, Body-Paper .653478 (beide mit unverändertem 2px-Raster); ursprünglicher Header-Ink .045381, Body-Ink .006608. Real vorhandene typische Buttonfarben sind Amber `245/178/114` und Mint `213/232/217`; die noch unbemalte 01-Fläche ist `255/241/207` (Papier). In der echten [Doti World-only-Referenz](../studio/cozy/hud/captures/00-world-only.png) waren Paper und Ink in allen getesteten Titel-/Act-Crops 0, allerdings stellenweise viel Mint in der Landschaft. **Tint allein ist darum ausdrücklich kein Nachweis.**

Paper- und Ink-Farbnachbarschaften bleiben exakt wie [ursprünglicher Cozy-Gate](E191-cozy-review-gate.md): Paper `R>=230,G>=205,150<=B<=237,R-G>=5,G-B>=12`; Ink `R<=58,32<=G<=110,35<=B<=115,G-R>=12,|G-B|<=25`. Zusätzlich Tint = Amber (`R>=215,145<=G<=220,60<=B<=160,R-G>=18,G-B>=20`) oder Mint (`145<=R<=225,175<=G<=245,155<=B<=237,G-R>=8,0<=G-B<=32,max-min<=65`). Die neue **separate** `ProductionHome`-Bereitschaft verlangt:

- Warmen tatsächlichen Papierkopf ≥.50 und Body-Paper ≥.30 auf unveränderten breiten Rechtecken. Titel lokal ≥.30 Paper und ≥.10 Ink (statt unspezifischem Header-Ink irgendwo neben dem erwarteten Titel).
- In **jedem** der drei tatsächlich lokalisierten Aktions-ROIs: ≥.55 Tint, ≥.006 Ink (= mindestens 16 streng qualifizierende dunkle Pixel), nicht nur eine Farbe oder bloße Texte. Der konservative Ink-Minimalwert liegt begründet unter dem gemessenen alten dünnen Solo-Text, in einer viel engeren Textregion statt dem gesamten Body; der hohe *zusätzliche* Tint-Nachweis unterscheidet den exakt beobachteten unbemalten frühen Frame. Dies ist ein technischer Bereitschaftsnachweis, **keine Legibilitäts-/Gestaltungsfreigabe**; der neue fette Text muss gesehen und beurteilt werden. Kein breiter Body-Ink-Schwellwert für die alte Studio/Home-, Settings-/HUD-Referenz geändert.
- Pixelgate nur bei tatsächlich exakt 1280×720. Kein Fallback bei fehlenden/geclippten/mehrzeiligen Anchors, ungültigen oder überlappenden ROIs, alten UI-Entities oder anderen Größen.

## Tatsächlicher Bevy-Witness statt fester Diagnosepositionen

`CozyCaptureSpec::production_home` bindet die vier echten lokalisierten Textwerte des frischen Home. Die vorhandene `CozyUiProbe` prüft weiterhin `InheritedVisibility`, Text-Alpha, berechnete Node-/Glyphenlayoutdaten, aktive primäre Window-Zielkamera, eindeutige Entities und exakt physische 1280×720. Produktions-Quads folgen dem echten Bevy-0.20.1-UI-Renderer (`UiGlobalTransform × [ComputedNode.content_box().min + glyph.position ± atlas_info.rect.size()/2]`). Jede Ecke jeder Glyphquad muss im linken Buch-Envelope (`[80,55,520,250]` Titel, `[80,140,520,625]` Aktionen) und ererbten Clip liegen; alle Glyphen sind auf einer Zeile. Enge min/max-Quad-Rechtecke mit 3px Rand, gültigen Maßen, kein Off-book-Clamping. Titel, Solo, Host, Join in tatsächlicher vertikaler Reihenfolge, paarweise nicht überlappend. `CozySemanticWitness` speichert die tatsächlichen ganzzahligen ROIs zusätzlich zu Kamera und vier eindeutigen Anchors; vor Request und beim Readback muss **derselbe** Witness einschließlich Geometrie vorliegen. Eine geänderte View/Geometrie oder nur alte Textentities reichen nicht. Capture-Log enthält die echten lokalen Regionen und Titel-/Action-Coverages (`gate=cozy-home-production`).

Die bestehenden Studio-Home/Settings/Hud/HudScan-Referenzgates und der alte Legacy-Black-Gate bleiben in ihrer alten Pixeldefinition unverändert; `CozyCoverage::ready(ProductionHome)` liefert absichtlich immer false, damit es dafür keine breitflächige Pixel-only-Alternative gibt. Ausschließlich der schon vorhandene explizite `-CozyHomeCapture`-Pfad der drei produktiven Home-Readbacks nutzt den neuen Zweig; Report/Draft/Settings bleiben Legacy, bestehende Zustands-/Report-/Build-/Receipt-Prüfungen und Bounded Retries unverändert.

## Prüfungen und tatsächlicher Status

- Lesende tatsächliche PNG-Auswertung oben (Originale 01–05 zusätzlich mit 2px-Raster verglichen; actual 02–05 gleiche lokale Action-Farbwerte), Originalhashes gegen den archivierten Stand geprüft. Wirkliche Vorherdiagnose: unbemalter Anfang vs bemaltes späteres Readback klar getrennt, World-only negativ. Kein neues Readback.
- Neue zentrale CPU-Tests vorbereitet: `e191_production_cozy_actual_partial_and_world_only_fail_local_button_readiness` (getrackte tatsächliche Originale 01/05 und World-only, alte allgemeine Studio-Schwelle, künstliche negative Tintfläche ohne Caption nur im Testbuffer, Fehlgröße und überlappende/Off-book-Region); `e191_production_glyph_regions_follow_quad_geometry_not_old_fixed_positions` (synthetische Glyphquad-Geometrie, verschobene echte Rechenposition, Off-book und Mehrzeiler); `e191_production_cozy_same_real_anchor_geometry_required_with_local_pixel_readback` (fehlende/unberechnete Texte, unterschiedliche Entities oder veränderte Geometrie trotz derselben Pixel, keine Geometrie, echte Pixelgegenbeispiele). Synthetische Witness-IDs bzw. alte visuell vermessene ROI sind **keine behauptete neue Live-UI**. Alte Doti-Original- und Legacy-Tests bleiben bestehen.
- `git diff --check` sauber. Diese Rust-Tests wurden im Feature **noch nicht** kompiliert/ausgeführt (zentraler CPU-/Buildslot beim Koordinator); separate tatsächliche Native-Gesamtabnahme nach Menü-Visualfix, inklusive neuer lesbarer vollständig überlappungsfreier Titel-/Button-Ansicht und DE/EN/Restart-Receipts, zwingend offen. Keine persönliche Freigabe oder weitere Qualitätsbehauptung aus diesem Diagnose-Gate.


**Tatsaechliche zentrale kombinierte Pruefung 3b27c97:** 560 bestanden, 0 fehlgeschlagen, 12 ignoriert (572 insgesamt), 10,91 s. Darin aktuelle echte aafa60f diagnostic PNG Positiv-/Negativreferenz, native glyph geometry/camera/clip/stale checks, neuer Titel-/Textlayout-ECS-Test und alle 539 unabhaengigen Gameplay-Tests. Kein neuer nativer Sichtpass allein aus CPU.
