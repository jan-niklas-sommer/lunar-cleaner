# E47 – Gasfelder, Leitungen, Solarzelle und Speicher

Gasfeldformation als flache grünliche, freigelegte Vorkommen; verhüllte Gasfelder erhalten weiterhin keine Renderentität. Gasanschluss mit eingebettetem Sockel, fiktiver eingefasster Anschlusshülse, eingefasstem Anzeigefeld; Leitung mit innen sichtbarer Rohrwand und getrennter Muffe; Pipeline-Knoten mit bodenfestem Gehäuse. Rohr-/Muffen-GLB Länge 1, Radius 1, Achse +Y für bestehende Großkreispfad-Transformation. Rohrenden werden vor jeder einzelnen Hülse verkürzt, kein doppelter deckungsgleicher Abschluss. Solarzelle mit gelagertem Mast, eingefassten Einzelzellen und rückseitigem Verbinder; Speicher mit eingefasster Anzeige, getrennten Buchsen und Befestigungsklemmen.

Das gebaute Objekt und die transparente Bauvorschau nutzen denselben ModelSlot, Vorschaufarbe per gemeinsamem ModelTint. Bestehende simulierte Zapf-/Laderadien und die Energieanzeigen bleiben autoritativ; das Modell fügt keine Spielwerte hinzu.

Overview-/Detail-PNG je GLB sind CPU-Projektionen; kurze/lange Leitungen, enge Knicke, Planetenkontakt, Blickstreiflicht, Kabelübertritt zur Ladestation und sichtbares Füllniveau in Bevy sowie Host/Gast sind noch als zusammenhängende Sichtprüfung auszuführen.

Originale prozedurale Geometrie: Dot/Astra, 26.12.2026, tools/model_art.py; keine Drittassets/Marken. Rechte/Weitergabe: ../registry/README.md.

## Tatsächlicher GPU-Befund (26.12.2026)

[Bevy-GPU-Kontaktbogen](bevy_contact.jpg): sämtliche sieben Modelle in Bevy 0.20/Vulkan importiert, je Übersicht/Detail, kein Import- oder Shaderfehler. Reale zusammengebaute Großkreisrohre, Vorschau-Endpunkt plus bestehende Leitungs-Gizmos, sichtbare Füllstandsdynamik und Host/Gast sind noch als zusammenhängende Spielprüfung offen. Innenhülsen sitzen nur an inneren Segmentgrenzen; Enden gehen in die jeweiligen Baukörper.
