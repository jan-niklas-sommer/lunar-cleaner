# Fahrzeugmodelle (noch nicht ins Spiel eingebaut)

Eigene, markenfreie Modelle im Stil von Ticket E226, vollständig per Python-Standardbibliothek erzeugt.

- `<fahrzeug>/build.py` erzeugt `<fahrzeug>/<fahrzeug>.glb`: `python -B unimog/build.py`
- `meshkit.py`: gemeinsamer Baukasten (gefaste Extrusionen, Drehkörper, Rohre, GLB-Export)
- `pruefen.py <glb>`: meldet Z-Fighting (Abstand unter 6 mm) und Fahrgestellteile im Reifenraum, vorn über ±0,42 rad Lenkeinschlag
- Vorschau: in diesem Ordner `python -m http.server 8791 --bind 127.0.0.1`, dann http://127.0.0.1:8791/vorschau.html?m=unimog
- Achsen: +X rechts, +Y oben, -Z vorn, Meter, Ursprung am Boden
- `python -B <fahrzeug>/build.py --schweben`: meldet Bauteile ohne Berührungskette zum Rahmen (Abstand über rund 1 bis 2 cm)
