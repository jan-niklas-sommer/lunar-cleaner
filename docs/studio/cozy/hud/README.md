# Glütchens Feldtasche · Gameplay-HUD

Der Spieler schaut auf den Planeten, nicht in ein aufgeschlagenes Buch. Seine Feldtasche sitzt am Bildrand: oben links der kleine Geldbeutel mit quittiertem Betrag und angeheftetem Zielzettel, gegenüber der Stationsfunk, am unteren Rand Werkzeugplakette und bei einer gültigen Messung der abgerissene Probenzettel. Eine Nachricht hängt nur so lange oben mittig, wie der Core sie liefert. Das Retikel wird zentriert, nicht an einer Kartenkante ausgerichtet.

[Vier native Zustände und Details auf einen Blick](Feldtasche-Ueberblick.jpg) · [früherer produktiver HUD-Look](../../../abnahme/e147/hud-after.png).

## Was die Bilder belegen

| Echter 1280 × 720-Bevy-Readback | Sichtbar |
|---|---|
| [00: HUD ausgeblendet](captures/00-world-only.png) | Dieselbe Kamera, derselbe E235-Himmel, dieselben 17 instanzierten Projekt-GLBs. Keine HUD-Reste. |
| [01: Unterwegs](captures/01-unterwegs.png) | Teamkasse und nächstes Werkzeug, Solofunk, Atem-Silhouette, Feldfortschritt, Zielpunkt. |
| [02: Bodenprobe](captures/02-bodenprobe.png) | Zwei Personen, Werkzeugwechsel, neue Feldanzeige und ein lesbarer Zettel mit Kristalleis und Resttiefe. |
| [03: Im Fahrzeug](captures/03-fahrzeug.png) | Fahrzeugstatus mit Tankstand, Rücknahme des Retikels, kontextuelle Nachricht; kein veralteter Scanner. |

Echter Vulkan-Readback auf RTX 5080, Bevy 0.20.1 und dem bestehenden Lunex-Pin. Das Beispiel prüft geladene HUD-Bild-/Font-Handles, vier externe Katalog-Icons und die Referenzmodelle, bevor es Belege schreibt. [Readback-Quittung](captures/readback.tsv). Projektfremde Epic-Overlay-JSON war unter Windows nicht auffindbar; der Vulkan-Adapter und sämtliche Readbacks funktionierten.

Die Inhalte in diesem Beispiel sind **Prüfzustände**, kein simuliertes Spiel, kein Messbeleg für tatsächlich erreichte Käufe und kein Nachweis funktionierender Koop-Replikation. Der Viewer versteht 1/2/3 für die drei Situationen und 0 für Ausblenden.

## Anschlusspunkte für das Kernteam

1. **Eine Instanz:** Nach dem bestehenden Lunex-Plugin den passiven `FieldHudPlugin` hinzufügen, nicht einen zweiten Bevy-/Lunex- oder Kamerastack. `HudViewport` mit der logischen Ausdehnung des aktiven lokalen UI-Targets beliefern (einschließlich produktivem UI-Skalierungsfaktor). Das schmale Fenster versetzt die Benachrichtigung unter den Kopfbereich; native Belege hier beziehen sich nur auf 1280×720. Kein zusätzlicher Cursor/Pointer-Handler; Zierknoten sind `Pickable::IGNORE`.
2. **Nur bestätigte Zustände abbilden:** Übersetze am Ende des vorhandenen HUD-Datenpfads in `HudSnapshot`. `wallet` übernimmt `money(ledger.money)`, `next_goal` den bestehenden `next_tool(...)`-Namen / sichtbaren Fortschritt. Der Funkstatus kommt aus `Players` und dem lokalen Sitzungszustand. Beim Kontextwechsel einmal den gesamten Snapshot ersetzen. Während Laden, Menü, Rejoin oder wenn der Core keinen gültigen lokalen Spieler hat: `HudSnapshot::default()`. Fehlende Information ist `None`, nicht eine erfundene Null.
3. **Werkzeug, Wärme/Energie und Fahrzeug:** `DeviceView` kommt aus eigenem Spieler, Inventar bzw. besetztem `Fleet`-Fahrzeug. Die bestehende Fachlogik wählt die derzeit relevante Anzeige (Tank, Jetpack-/Wärmereserve, Eisfeldfortschritt). Nur den fertigen Text und normalisierten Wert als `MeterView` übergeben. Weder Geld, Verbrauch, Preis noch Schmelzgrenze werden im Skin berechnet. Keine Wärmeanzeige erfinden, wenn ein Gerät keine solche Ressource hat.
4. **Entdeckungen respektieren:** Scanner ausschließlich über die bestehende gültige Messung, einschließlich `ScannerFrame::reading(epoch, tool)`, richtiger Freischaltstufe und aktueller Zielzelle abbilden. Bei unbekanntem Material kein Icon, bei ungültigem Ziel den ganzen `scan`-Zettel weglassen.
5. **Kontext und Barrierefreiheit:** Vorhandene `HudFeed`-/Toast-Priorisierung und Lebensdauer beibehalten, nicht die Events zweimal verbrauchen. Neue lokale Hinweis-ID aktiviert maximal 180 ms sanften Papiereinlauf, reduzierte Bewegung wirkt sofort. Beim Epoch-Wechsel lokale Hinweis-ID und Snapshot zurücksetzen. Eingabemodus steuert `active`, die aktive Perspektive `reticle`; `None` blendet optionale Docks aus. Lange Detailtexte, Produktionssummen, Preise und Diagnoseinformationen im Feldbuch/Detailpanel weiter erreichbar halten; nicht ersatzlos streichen.
6. **Weiter offen:** Produktive zentrale Registrierung/Adapter, Textschlüssel für die deutschen aufgedruckten Rubriken, Langtexte/weitere Sprachen, UI-Skalierungs-/Hochformatgrenzen und Mehrspielerwechsel auf der echten Spielroute separat vom Kernteam prüfen. Keinen kompletten HUD-Austausch aus diesen vier Studio-Bildern ableiten.

## Quellen, Layout und Wiederholung

Acht editierbare SVG-Stanzformen in `assets/studio/cozy/hud/source/`, in Eigenarbeit für dieses Repo angelegt. `source/render.py` rastet sie mit resvg-py + Pillow offline auf 2× RGBA; keine Fonts oder Texte werden eingebrannt. Acht Laufzeit-PNGs zusammen **67.427 Byte**. Fira Sans aus dem vorhandenen Projekt-Fontbestand. Die vier referenzierten Welt-/Ausrüstungs-Icons werden **nicht** kopiert oder neu gestaltet; sie gehören zum gemeinsamen Cozy-Katalog (Atem, Feuerzeug, G-Klasse, Kristalleis, 48 px). Quelldateien und Rechte der bestehenden Welt bleiben unberührt.

```powershell
cargo test --locked --offline -j4 --example studio_cozy_hud -- hud::tests:: --test-threads=2
cargo run --locked --offline -j4 --example studio_cozy_hud
# Nicht vorhandenen absoluten Zielordner verwenden; benötigt die gemeinsam eingecheckten Cozy-Icons.
cargo run --locked --offline -j4 --example studio_cozy_hud -- --proof C:\temp\eisplanet-hud-neu
python docs/studio/cozy/hud/check_readback.py
```

Drei CPU-Regressionsprüfungen bestanden: ungültige/bruchteilsfremde Balkenwerte; unsichtbare/gesperrte Daten; UTF-8-Kürzung. Der native Vergleich hier nutzt denselben Weltframe: über der Schwelle 14/255 ändern sich 46.183 / 61.593 / 51.113 Pixel gegenüber „ohne HUD“. In den mittleren 650×350 Pixeln sind es 127 / 127 / 0, genau der Zielpunkt bzw. sein bewusstes Fehlen. Beim ersten 1:1-Vergleich ragte der Zieltext links aus seiner Papierform. Deren Seitenverhältnis wurde korrigiert und nativ nachgeprüft, nicht nachträglich in den Screenshot gemalt.