# Waldflotte 4 · Dächer, Rundumsicht und Transportflug

**Stand vom 28. Dezember 2026.** Die Fahrzeugänderungen aus `50f462a2` und der optionale Start zu Fuß aus `5a916d80` sind im gemeinsamen Spielpfad `69bd575a` enthalten. Der Nachtrag `0a803e8d` setzt bei verdeckten Dächern die Suche hinter den zuletzt geprüften Stellen fort. Er entstand nach dem Einfrieren der ersten Gesamtprobe.

## Bedienung in der Beta

In der Gesamtprobe mit `--gesamtprobe --fahrzeuge --probefahrt` beginnt man neben der G-Klasse. F steigt ein oder aus. Im Stand kann man am Hof über die Ziffern das Fahrzeug wählen. Die Probe schreibt keinen Karrierespielstand.

| Taste | Fahrzeug | Funktion |
| --- | --- | --- |
| 1 | G-Klasse | Fahren und aussteigen |
| 2 | Cessna | Fliegen und landen, ohne Wärmegerät |
| 3 | Unimog | Dachglocke mit 36 m Reichweite, feste Front mit 4,8 m Fächerbreite |
| 4 | Hovercraft | Doppelgebläse mit 43 m Reichweite, feste Front mit 6,4 m Fächerbreite |
| 5 | UFO | Senkrechter Heizstrahl unter der Scheibe |

M schaltet bei 3 bis 5 von Aus über Auto und Manuell wieder auf Aus. X schaltet sofort ab. In Manuell die linke Maustaste zum Heizen halten. Maus, Pfeiltasten oder rechter Stick richten bei 3 und 4 die Kamera und das Dachgerät aus. C zentriert die Sicht. V wechselt zwischen Außenansicht und Zieloptik. Die Front bleibt in Fahrtrichtung. [Bedienzettel mit Controllerbelegung](../../assets/forest_fleet/Liesmich.txt)

## Verhalten im Dorf

1. Die [Automatik](../../src/forest_planet/fleet/houses.rs) sucht an der aktiven Frostgeometrie der geladenen Gebäude nach erreichbaren Stellen. Hohe Flächen erhalten Vorrang. Ein näherer fester Gegenstand oder der Boden kann den Strahl abfangen. Bereits abgetauter Gebäudefrost bringt keinen neuen Treffer.
2. Ohne erreichbares Haus prüft die [Zielsuche](../../src/forest_planet/fleet/target.rs) zuerst die Fahrspur und dann die seitlichen und rückwärtigen Sektoren. Ist die Umgebung frei, schwenkt das Gerät weiter. Im HUD erscheinen je nach Zustand „Haus im Fokus“ oder „Rundumsuche“.
3. Im manuellen Modus läuft die [Kamera](../../src/forest_planet/fleet/drive.rs) ohne seitlichen Anschlag um das Fahrzeug. Der Blick geht zum gemeinsamen Zielpunkt. Die beiden Achsen erlauben volle Drehungen und bis zu 65° Neigung nach oben. Nach unten begrenzen Tank und Rotor die Bewegung je nach Richtung auf maximal 42°.
4. Eine einzelne Öffnung vorn verteilt die Wärme breiter. Die Karosserie und die Kollisionsform bleiben unverändert. Von den maximal 18 bzw. 36 m² pro Zehntelsekunde erhält die Front zuerst bis zu 5,4 bzw. 7,92 m². Die tatsächliche Fläche hängt von Schnee, Bewegung und Überlappung ab. Das [Gesamtbudget](E275.md) bleibt gleich.
5. [Gebäudekontakte](../../src/forest_planet/fleet/houses.rs) verändern dieselben Objektmarken wie die Handgeräte. Sie erzeugen weder Bodengutschrift noch Geld. In der [Karriere](../../src/forest_planet/fleet/save.rs) werden Marken, Boden, Fuhrpark und Guthaben zusammen im bisherigen Slot `Fahrstand/waldflotte-v1.bin` gespeichert. Der neue Leser übernimmt V1. Nach dem Speichern im V2-Format wird ein V2-fähiger Build benötigt.

## Belege

- **Modelle** · [Frühere Cessna im Spiel](E282/2-arbeit.jpg), [freie Unterseite in V4](E283/flugtransport-buschflugzeug.jpg), [Modellübersicht](E283/flugtransport.jpg), [Bewegung beider Dachgeräte](E283/flugtransport-schwenk.mp4) und [endgültiges Lager bei 65°](E283/flugtransport-unimog-lager.jpg). Der Blender-Clip entstand vor der Verlängerung des innen liegenden Unimog-Zapfens. [Details zu den Anschlüssen und Detailstufen](E283.md)
- **Logik** · [33 gezielte Rust-Prüfungen und 9 Python-Prüfungen](Waldflotte4/Logik.txt) bestanden auf Windows, Stand `0a803e8d`. Der Rust-Testbuild nutzt den gemeinsamen Einstieg `examples/forest_planet_global_play.rs` mit Bevy 0.20.1. Die Prüfungen liefen ohne Grafikfenster.
- **Zielszene** · Der [Hüttentest](../../src/forest_planet/fleet/houses_test.rs) lädt ein originales Dachschnee-Mesh aus der Siedlung am Startort von Welt 42. Beide Geräte wählen das Dach selbstständig. Eine Wand blockiert den Treffer. Ohne Wand entsteht genau eine Marke. Bei einem zweiten Treffer auf derselben Stelle bleiben Marke, Bodenfläche und Geld unverändert. Überprüft sind auch Außenansicht und Zieloptik bei 0°, ±90° und ±179° mit angehobenem Lauf.
- **Weitere Regressionen** · [Drehen, fester Frontanschluss und Einstieg](../../src/forest_planet/fleet/tests.rs), [Suche nach Seitenzielen und vollständiger Umlauf](../../src/forest_planet/fleet/target.rs), [alte und neue Spielstände](../../src/forest_planet/fleet/save.rs), [Kontaktfeedback und Abschalten](E284.md).

## Offene Abnahme

In der gepackten Gesamtprobe bleiben Kameragefühl in Fahrt, Sicht bei Hindernissen, Breite der freigelegten Spur und der sichtbare Rückgang von Dachschnee im Zusammenspiel mit den Effekten zu prüfen. Der Klangvergleich und die gemeinsame Host-Gast-Fahrt mit Wiedereinstieg auf zwei Rechnern stehen aus. Die alten Aufnahmen aus Waldflotte 3 zeigen den damaligen Stand. Playtest-Feedback ausstehend.
