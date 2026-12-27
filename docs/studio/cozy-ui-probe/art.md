# Das Expeditionsfeldbuch · UI-Stilstudie (offen)

Interaktive Art-Direction-Probe, keine Umstellung von E33 oder E191. Vorlage für den Vorher-Vergleich: `docs/abnahme/E33-native/E33-Menue-Ueberblick.jpg`. Die frühere Station wirkte durch schwarze Rechtecke, Warnleisten und scharfe horizontale Raster wie eine technische Konsole. Hier packt die Crew ihr eigenes Feldbuch aus: gebogene Seiten, Nähte am Leinenrücken, vier eingefasste Bindungen, drei Register, eine kleine Landschaftszeichnung im Rand und eine echte Glütchen-Klebevignette. Das Buch bleibt ruhig. Die lebendige Spielwelt rechts übernimmt die großen Farbflächen.

**E226-Zielrichtung:** freundliche klare Silhouetten, kühles Eis und warme Technik-Akzente. Keine Illustration, Marke oder Figur aus dem Stilvorbild übernommen. Die Figur stammt unverändert aus dem hauseigenen E149-Master `assets/ui/svg/heater/erklaeren.svg` (Credits der Familie ebendort). Die Rahmung, Landschaft, Konturen, Icons und Bedienlaschen sind neu. Das Papier ist nicht der gesamte Bildschirmhintergrund. Die Szene soll auch ohne das UI ein Spiel sein.

## Einsatz im nativen Menü

Alle Namen unter `assets/studio/cozy-ui-probe/`. Die editierbare Quelle jedes PNG liegt unter `source/<Name>.svg`. Keine Texte in den Bilddaten. Schriften wie in E33: Fira Sans Regular/Bold aus den vorhandenen Projektfonts, nicht installieren oder einbetten.

| Raster / Original | Verwendungsregel |
| --- | --- |
| `fieldbook` 600×704 | Seitenverhältnis beibehalten, links verankern. Bei 1280×720 ca. 480 px breit. Textbereich im Master x=66..544/y=55..655, unten rechts Raum für die Landschaft lassen. |
| `button-primary/rest/hot/down/disabled` je 440×72, Namensschema `button-<Zustand>.png` | Primärer Einstieg in warmem Apricot. Zweite Wahl in Mineralmint. Hover/Fokus zeigt eine neue Kontur; gedrückt sinkt das Papier in den Schatten. Gedämpfte Lasche mit Schraffur (nicht nur Helligkeit) = inaktiv. Native Hitbox aus Layout, nicht aus Texturalpha. |
| `focus-ring`, `error-ring` je 440×72 | Pixelgenau übereinanderlegbar. Tastaturfokus = doppelte Außenlinie, Eingabefehler = separates inneres Warnzeichen + Unterstreichung. Beide Zustände müssen zusammen lesbar sein. Fehlergrund zusätzlich als echter Text. |
| `icon-solo/duo/settings/back` je 64×64, `icon-<Funktion>.png` | Ein Helm, zwei versetzte Helme, Maulschlüssel, Rückpfeil. Nie ohne zugänglichen nativen Aktionsnamen. |
| `glutchen-sticker` 128×128 | E149-Original mit hellem Papierbeschnitt und kleinem Befestigungsstreifen, kein neuer Roboter. Einmal als Begleiter statt an jeder Schaltfläche. |

**Farben und Lesbarkeit:** Stationstinte `#173D42`. Berechneter sRGB-Kontrast gegen die untexturierte Grundfarbe: Papier `#FFF1CF` 10,51:1; Apricot `#F5B272` 6,45:1; Mineralmint `#D5E8D9` 9,19:1; Hover 8,14:1; gedrückt 5,66:1; inaktiv 8,68:1. Legende und Hilfetext nicht durch reduzierte Deckkraft abschwächen. Bedienflächen nicht über die Randzeichnung legen.

## Wiederaufbau

1. Für künstlerische Änderungen die SVG-Master direkt bearbeiten.
2. Mit dem im Projekt verwendeten Autorentool `resvg_py` (hier lokal vorhandene Distribution 0.5.0, kein Download, keine Runtime-Abhängigkeit) aus dem Repository: `python assets/studio/cozy-ui-probe/source/build.py`. Ohne Schalter bleiben vorhandene SVGs unverändert; nur die PNGs werden neu gerastert.
3. Nur zum absichtlichen Zurücksetzen der SVGs auf die Konstruktionsvorlage: denselben Befehl mit `--rebuild-masters`. Überschreibt manuelle SVG-Änderungen.
4. Der Builder nutzt keine Systemfonts, Netzwerkbilder oder Zufallswerte ohne Seed.

**Source-QA:** 13 PNGs, 104.458 Byte zusammen, transparente Ecken bei allen; Formate 600×704, 440×72, 64×64 und 128×128 geprüft. Dies sind Asset-Prüfungen, keine GPU- oder vollständige Barrierefreiheitsabnahme. Die eigentliche Bildwirkung und Maus-/Tastaturinteraktion bitte im nativen Lunex-Beispiel beurteilen. Keine Änderung der laufenden Produktionsmenüs.