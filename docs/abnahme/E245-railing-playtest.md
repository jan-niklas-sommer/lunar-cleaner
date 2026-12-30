# E245/E278 – Atem am Geländer: Playtestbefund und begrenzte Stehkompensation

**Status: offen.** Reale Spielmeldung vom 30.12.2026 ca. 17:42 MEZ: Hauch/Atem taut den Boden, das vereiste Geländer am Dorfhaus dagegen nicht. Der Korrekturkandidat ist noch nicht kompiliert oder nativ abgenommen.

## Tatsächlich vorhandener Beleg

- Build 5713ae5e, Frostspuren Compact-Solo-Preview (Standard-Naturbank, Legacy-2-km-Profil); `E:/lunar-cleaner-playtests/Frostspuren-5713ae5e/last-launch.json`.
- `native-20261230-165535814-out.log`: `E245_NATIVE_OBJECT_SCENE` anfangs `marks_revision=0`, `building_reads=216`, `roofs=25`, `roof_icicles=145`, `unsupported=0`; danach Quellen zwischengespeichert (`building_reads=0`) und Objekt-Markenrevision weiterhin null. `native-20261230-165535814-err.log`: 12 Atem-Audiostarts (Revisionen 1–12), und Boden-Schmelzsignale. Kein positiver Nachweis eines Objektkontakts. Die konkreten Blick-/Kontaktentfernungen wurden nicht protokolliert.
- Im statisch verfolgten Compact-Solo-Pfad wird die gemeinsame Objekt-Autorität benutzt. Die geladene Frost-GLB-Familie enthält `Frost_Gelaender_*` mit Material `Snow`; Beispielgeometrie: Ankerhöhe 1,26 m, lokaler Y-Bereich etwa -0,03 bis +0,12 m. Die Quellenklassifikation akzeptiert diese als kleine Frostablagerungen. Keine belegte fehlende Geländer-Geometrie.
- Konstruktiver Konflikt: Atem hat 0,5 m Nennreichweite. Die bisherige Stehkompensation verlängert nur die Bodensuche (bis etwa 2,15 m), der echte Objektkontakt wird dagegen strikt bei 0,5 m von der Kamera abgewiesen. Ein niedriger Geländerfrost kann selbst bei praktisch senkrechtem Blick aus normaler Standposition über 0,5 m entfernt liegen. Das erklärt den Unterschied plausibel, belegt ohne Blick-/Punktdaten jedoch nicht jeden einzelnen Fehlversuch.

## Korrekturkandidat

Die gemeinsame Zielentscheidung und der Verbrauchsempfänger in `global_object_heat.rs` erlauben für Atem und Feuerstein im Stehen nur die Höhenkompensation: echter erster sichtbarer Frostkontakt unter der Kamera, radial-tangentialer Abstand höchstens die unveränderte Nennreichweite, Gesamtstrecke höchstens bestehende Steh-Suchdistanz. Nennkontakte bleiben unverändert, andere Werkzeuge ohne diese Kompensation. Hindernisse, Boden-vor-Objekt, echte Kontaktgeometrie, lokale Marken, Kadenz, Budget und Radius bleiben unverändert. Kein Geländer-Kompletttausch, keine globale Froständerung, keine Auszahlung durch Objektkontakt. Keine Katalogwertänderung.

Erweiterter bestehender CPU-GLB-Fixture `forest_global_frost_scene_cpu`: reale geladene Geländerdreiecke und unabhängige erste Sichtstrahlen; nahe stehende Position über 0,5 m optischer Strecke, zu weit horizontal, geduckter Nennkontakt und fehlende Kompensation, von einem Mesh-Hindernis verdeckter Kontakt einschließlich Empfänger-Revalidierung; lokale Marke ohne Boden-/Geldänderung, benachbarte reale Froststelle unverändert, stehender Boden erzeugt weiterhin eigenes kleines Flächenreceipt.

## Noch offen

- Cargo-Kompilierung und Fixture mit exakt gestagten Dorf-GLBs und balancing.toml ausführen; bislang ausschließlich statische Quellprüfung und rustfmt-Parser, kein CPU-Testlauf oder GPU-Lauf.
- Native aktuelle Compact-Solo-Probe: mit sichtbarem vereistem Geländer auf normaler Standhöhe von außen und Veranda aus, auch geduckt; kurz hauchen, Objekt-Mark-Revision und lokale Schmelzverformung vor/mittig/nach kontrollieren. Zu weit seitlich und sichtbarer Holzblocker keinen Kontakt; Boden weiterhin separat; kein Objektgeld. Beide Startwerkzeuge und Koop-Host/Gast im E250-Paket nachweisen. Erst nach echter positiver Probe schließen.