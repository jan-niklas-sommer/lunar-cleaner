# E41 – Winterfiguren und Handschuhe

- host.glb: orange Teamstreifen und Schulter-/Kniepolster; guest.glb: violett. Beide haben die gleiche Geometrie, lokale Fußpunkte, eingerahmtes Visier/umlaufenden Dichtungsrand, Nackenring, Rucksack, Hosengelenke, separate Stiefel und Manschetten.
- hand_r/hand_l: gepolsterte Handfläche, Daumenballen, vier gegliederte Finger mit benannten Drehpunkten und separate Manschetten; Wurzel ist das Griffzentrum. Die sichtbaren Hände folgen der lokalen Kamera bzw. dem Werkzeugmount und verschwinden im Fahrzeug. Der Partnerkörper bekommt Höhe und Blick aus den bestehenden Posen, Gelenke aus dem sichtbaren Bewegungszustand.
- Kritische Sichtprüfung: host/guest/hand_r/hand_l Overview- und Detail-PNG sind CPU-Projektionen derselben exportierten Meshes. Bevy-Import, Ego-Griffkontakt, Durchdringungsprüfung aller Werkzeugvarianten, maximale Beugung im Bevy-Import bleiben getrennt zu prüfen. Flexible Ellenbogen-/Finger-Nähte besitzen echte glTF-Skins (je zwei Knochen, normalisierte vierkanalige Gewichte, inverse Bindematrizen); die fest gepolsterten Teile sitzen auf starren Gelenkknoten. Open-/Closed-/Bend-PNGs visualisieren dieselbe gewichtete Geometrie in einer unabhängigen CPU-Projektion.

Originale prozedurale Geometrie: Dot/Astra, 26.12.2026, tools/model_art.py. Keine fremden Modelle, Texturen, Marken oder Credits. Nutzung/Weitergabe im Spiel gemäß Modellvertrag und Gesamtrepository: ../registry/README.md.

## Tatsächlicher GPU-Befund (26.12.2026)

[Bevy-GPU-Kontaktbogen](bevy_contact.jpg): die korrigierten vier GLBs mit echten Skins wurden erneut im Bevy-0.20/Vulkan-Renderer importiert (Host/Gast je 71 Mesh-Bounds, Handschuhe je 16), beide Ansichten ohne Import-/Shaderfehler. Sichtbefund: einheitliche Helmkontur mit bündigem Visierrahmen ersetzt die zuvor kleine Naht; Fingerverbindungen nach hinten verkleinert. Statische Bilder belegen nicht den tatsächlichen Werkzeugkontakt bei maximaler Bewegung.
