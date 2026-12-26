# E94 – adaptiver Tiefenspeicher

## Entscheidung

E90 bleibt das Referenzraster: 2,5 cm × 2,5 cm je Zelle, 64 × 64 Zellen je Kachel (1,6 m Kantenlänge). Bei R = 2.000 m ergeben sich ca. 80,4 Mrd. Referenzzellen. Der bisherige Flächenmodus und PatchBits bleiben unverändert.

Der neue Speicher nutzt nur tatsächlich veränderte Kacheln in einer geordneten Map. Eine Baseline aus eingefrorenem Seed/Generatorprofil liefert die Schichten auf Anfrage (E96), von unten nach oben. Jede Schicht hat die stabile Material-ID 0–7 (E93) und ganze radiale Millimeter. Die feinste Referenzzelle speichert nur den kumulierten Abtrag und einen ganzzahligen Restwärmezähler pro Zelle (Volume V1 nach E97: effektive 10^-6 Mikro-SWE, keine physikalischen Joule). Die ursprüngliche Materialzusammensetzung wird nicht dupliziert. Ein vollständig freigelegter Bereich ist vom Abtrag aller seiner generierten Schichten abgeleitet und braucht nur einen Abschlussmarker; die Feldabschluss-Ledger-Ebene folgt in E97.

Ein einheitlicher Bereich kann jederzeit in vier identische Kinder zerlegt werden. Eine Vereinigung erfolgt ausschließlich bei exakt gleichen Zellzuständen, niemals per Durchschnitt. Verschiedene ursprüngliche Materialien sind dabei kein Problem, weil die Baseline für jeden Ort unverändert bleibt. Bei uneinheitlicher Baseline misst der Speicher bis zur feinsten Zelle. Nur ein **nachgewiesener** identischer Ausgangsaufbau über einen ganzen Bereich darf die Baseline-Uniformitätsabfrage beschleunigen. E96 sollte diese Beschleunigung nutzen, statt vor der Kachelmessung eine globale Tiefenmatrix anzulegen. Kein Rückgriff auf Renderknoten oder Kamerazustand.

Die Summen je Material sind ganze Zell-mm (u128); umgerechnet entspricht ein Zell-mm 0,000000625 m³ nomineller Referenzfläche. E97 ordnet diesem Raster ggf. die genaue Hex-Referenzfläche zu. Vorher/Nachher-Bilanz und Restwärme werden je Edit geliefert. Die Anwendung der Energie, Widerstände, Preisberechnung, automatisch abgetragene 2 % und Abschlussbuchung sind nicht E94.

## Schnittstellen

- `Baseline::column(PatchKey, x, y)` und optional `uniform(PatchKey, Region)` liefern den unveränderlichen Aufbau. `Region::global_xy` verwendet i32, auch für negative Kacheln.
- `DepthStore::edit_mask` bearbeitet eine durch die tatsächliche Feldgrenze beschnittene PatchBits-Maske. Die Editfunktion erhält Ausgangssäule, bisherigen Tiefenzustand und Anzahl identischer Zellen; sie muss pro Zelle dieselbe Wirkung liefern. Ungleich verteilte Energie vorher durch mehrere Masken abbilden. Nicht innerhalb des Callbacks Geld buchen: bei ungültigem Zustand wird die ganze Kacheltransaktion verworfen.
- `sample_column`, `measure_mask` und `visit_changed_regions` liefern exakte Höhen-/Materialdaten und räumliche Teilquadrate, nicht zufällig veränderte Details.
- `take_dirty` liefert jeden veränderten Schlüssel einmal in stabiler Reihenfolge. `changed_keys` gibt nur existierende geänderte Kacheln zurück.
- `snapshot_patch`/`install_patch` verwenden eine kanonische, Little-Endian Kachelnutzlast Version 1. Keine Deserialisierung eines beliebig großen rekursiven Vektors. Ein leeres oder fertiges Quadrat benötigt nur ein Byte Knoteninhalt, einheitliche Teildicke + Wärme 13 Byte. Mit Versionsbyte und maximal 1.365 Verzweigungen und 4.096 nicht einheitlichen Blättern beträgt die absolute Obergrenze **54.614 Byte pro Kachel**. Tiefenlimit sechs, vorherige Längen-/Versionsprüfung, abgeschnittene, überzählige und nicht kanonische Daten werden verworfen. `validate_patch` prüft zusätzlich gegen die echte Feldmaske und Baseline. Save/Netz müssen Schlüssel, Profil, Gesamtnutzlastgrenzen, Sequenz und Prüfsumme kapseln (E102/103).
- Nach geprüftem und bilanziertem Feldabschluss darf E97 unbenötigte Details mit `forget_patch` freigeben. Dieses erzeugt ein Löschdelta. Ein Gäste-Install erzeugt kein neues Host-Delta.

## Regressionen und Messung

Sechs gezielte Rust-Kerntests:
1. Teildicke/Wärme in einem vollständigen Quadrat, einzelnes abweichendes Blatt, erneute Verdichtung: 1 → 25 → 1 Knoten, gleiche Material- und Wärmebilanz wie direkte Bearbeitung. Fertigzustand zwei Byte inkl. Version.
2. Gemischte Baseline mit wechselnden Schichten: exakt gleiche Materialbilanz wie Einzelzellen-Orakel bei gleicher Abtragsmenge; gleiches Delta verdichtet trotz Materialwechsel.
3. 16 Zellen (0,01 m²) sammeln vier Impulse Restwärme ohne Abtrag, fünfter Impuls erzeugt quantisierten Abtrag; Dirty-Entdoppelung und Freigabe.
4. Fehler- und Snapshotprüfungen einschließlich falscher Länge, Version, überschüssiger/trunkierter Daten, tiefer Rekursion, ungültiger Koordinaten, Feldgrenzen, zu großer Abtragsmenge und transaktionalem Rollback.
5. Maximale Schachbrettbelegung: 5.461 Knoten und exakt 54.614 Byte, kanonischer Snapshot und spätere kompakte Aktualisierung identisch im zweiten lokalen Speicher. Das ist **kein Netzwerktest**.
6. Ungültige Baseline-Schichten, Sondermarker und Restwärme auf vollständig freiem Grund werden abgewiesen.

**Vorläufige Teilprüfung:** Alle sechs reinen Tiefenspeichertests am Arbeitsstand E94 per Rust 1.99.1, x86_64 Windows, separatem Rust-Testprogramm mit den unveränderten PatchKey/PatchBits-Signaturen ausgeführt: 6/6 bestanden. Dieses Programm ersetzte ausschließlich die nicht verwendete PlanetGrid-Schnittstelle; der E90-Messpfad wurde bewusst nicht ausgeführt. Es ist keine integrierte Bevy- oder Cargo-Prüfung.

**Reproduzierbare integrierte Messung:** Hauptagent führte aus:
~~~
cargo test --offline planet::depth_store::tests
cargo test --offline planet::depth_store::tests::e90_workloads -- --ignored --nocapture
~~~
Der zweite Test verwendet wirklich PlanetGrid R=2.000 m/Zielfläche 10.000 m² (4.842 Felder) und protokolliert Nullzustand, 1.000 Atemimpulse auf 16 Zellen, 5×12m breite Spur über 32 Kacheln, fertige Spur, je eine verstreute Restzelle im Zentrum jedes vierten Feldes und Wiederinstallation aller veränderten Kacheln. Angegeben werden tatsächliche Laufzeit, Knoten/Änderungen, kanonische Datenbytes und Nutzdatenuntergrenze inklusive Map-Schlüssel/Werte und Arc-Knoten (keine RSS-Messung, keine erfundenen Allocator-Kosten). Die Baseline- und Maskenaufbereitung liegt außerhalb der Speicherzeitmessung. Das Rechteck und die Testwärme sind feste Messgrößen, keine Spielbalancingwerte. E96/E97 messen später mit echter Baseline/Toolenergie, E102/E103 im echten Save/Netzlauf. Messergebnisse siehe unten.

## Integrierte E90-Messung

Im integrierten Cargo-Lauf des Hauptagenten am 26.12.2026 bestanden 174 aktive Regressionen einschließlich aller sechs E94-Tests. Der opt-in E90-Lasttest bestand mit dem tatsächlichen PlanetGrid (4.842 Felder, 80.424.771.932 nominelle Zellen):

| Speicherpfad | Gemessene Zeit | Ergebnis |
|---|---:|---|
| Unberührter Speicher | — | 48 Byte Nutzdaten, keine Kachel |
| 1.000 Atemimpulse auf 16 Zellen | 4,7771 ms | 258 Byte kanonische Nutzlast |
| 5 × 12 m breite Spur (96.000 Zellen) | 0,0449 ms | 1.332 Byte kanonische Nutzlast |
| Verstreute Restzellen, zusammen 1.244 veränderte Kacheln | — | 862.720 Byte Nutzdatenuntergrenze, 46.564 Byte gesamte kodierte Kacheln |
| Wiederinstallation dieser Kacheln | 0,9289 ms | kanonische Nutzlast unverändert |

Die Zeiten sind CPU-Speicheroperationen am Testrechner mit kontrollierter Baseline, nicht Spiel-Frametime, Netztransfer oder E96-Generierung. Die große Welt bleibt ohne globale Zellmatrix; E94-Kriterien technisch nachgewiesen. Vollständige Spielintegration und neues Speichern/Koop folgen E97/E102/E103.
