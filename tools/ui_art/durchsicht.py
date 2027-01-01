"""Baut die eigenstaendige Durchsichtsseite: python -B tools/ui_art/durchsicht.py <basis-rev> [stil]

`stil` zeigt die aus ansichten.html gerenderten Spielfenster statt der Einzelgrafiken."""
import base64, html, pathlib, subprocess, sys
R = pathlib.Path(__file__).resolve().parents[2]; REV = sys.argv[1]; OUT = R / "art/ui-grafik/durchsicht.html"
I, C, MS = "assets/ui/alw/icons/raster/", "assets/studio/cozy/icons/", "assets/ui/alw/map_settings/"
def uri(b, p): return f"data:image/{'jpeg' if p.endswith('jpg') else 'png'};base64," + base64.b64encode(b).decode()
def neu(p): return uri((R / p).read_bytes(), p)
def alt(p): return uri(subprocess.run(["git", "show", f"{REV}:{p}"], cwd=R, check=True, capture_output=True).stdout, p) if p else None
W = dict(atem="Atem", feuerstock="Feuerstock", feuerzeug="Feuerzeug", sturmfeuerzeug="Sturmfeuerzeug", bunsenbrenner="Bunsenbrenner", unkrautbrenner="Unkrautbrenner", doppel_unkrautbrenner="Doppel-Unkrautbrenner", flammenwerfer="Flammenwerfer", grosser_flammenwerfer="Großer Flammenwerfer", lava_gun="Lava Gun", lavawerfer="Lavawerfer", plasmapistole="Plasmapistole", plasmagewehr="Plasmagewehr", plasmawerfer="Plasmawerfer")
V = "art/ui-grafik/vorschau/"
S = [("Kaufmenü", "Auswahl und Kaufknopf tragen die Plakette, der Rest ist Schrift wie im Hauptmenü.", [("shop", "Werkbank"), ("versorgung", "Versorgung und Forschung")]),
 ("Anzeigen im Spiel", "", [("hud", "Zu Fuß"), ("fahrzeug", "Im Fahrzeug")]),
 ("Fenster", "Listen und Karte auf dunklem Grund, Seiten zum Lesen auf Elfenbein.", [("garage", "Fahrzeughalle"), ("karte", "Weltkarte"), ("spuren", "Frostspuren"), ("museum", "Heimatmuseum")])]
STIL = len(sys.argv) > 2 and sys.argv[2] == "stil"
G = [("Ladebildschirm", "Im Browser aus den echten Ringpixeln, Positionen und der Lademiniatur nachgebaut, kein Foto aus dem Spiel.", "riesig", [("laden", "Ladering", None, "art/ui-grafik/vorschau/laden-nachher.jpg")]),
 ("Werkzeuge im Shop", "Motive unverändert. Neu ist die Schärfe: 512 statt 192 Pixel, hier in der Größe des großen Shopbilds.", "gross", [(k, v, I + k + "-192.png", I + k + "-512.png") for k, v in W.items()] + [("jetpack", "Jetpack", "assets/ui/catalog/jetpack.png", I + "jetpack-512.png")]),
 ("Fahrzeuge", "Neu aus den Spielmodellen gerendert.", "", [(k, v, C + f"equipment/raster/{a}-48.png", I + k + "-512.png") for k, v, a in [("g_klasse", "Geländewagen", "g_klasse"), ("unimog", "Unimog", "unimog"), ("hovercraft", "Hovercraft", "hovercraft"), ("cessna", "Buschflugzeug", "cessna"), ("ufo", "Ufo", "raumschiff")]]),
 ("Roboter und Versorgung", "Im Shop stand hier bisher nur der Titel, ohne Bild.", "", [(k, v, None, I + k + "-512.png") for k, v in [("kleiner_roboter", "Kleiner Roboter"), ("grosser_roboter", "Großer Roboter"), ("speicher", "Speicher"), ("solarzelle", "Solarzelle"), ("gasanschluss", "Gasanschluss"), ("pipeline", "Pipeline"), ("gasgenerator", "Gasgenerator")]]),
 ("Forschung", "Im Shop stand hier bisher nur der Titel, ohne Bild.", "", [(k, v, None, I + k + "-512.png") for k, v in [("thermodynamik", "Thermodynamik"), ("geologie", "Geologie"), ("maschinenbau", "Maschinenbau"), ("robotik", "Robotik"), ("plasmatechnologie", "Plasmatechnologie")]]),
 ("Karte und Bodenprobe", "", "", [(k, v, C + f"status/raster/{k}-48.png", I + k + "-512.png") for k, v in [("nav-map", "Karte"), ("nav-homebase", "Homebase"), ("ice-snow", "Schneeprobe")]]),
 ("Menü", "", "", [(k, v, f"assets/studio/cozy/menus/{k}.png", f"assets/ui/alw/menu/{k}.png") for k, v in [("icon-solo", "Solo"), ("icon-duo", "Koop"), ("icon-settings", "Einstellungen"), ("icon-back", "Zurück")]]),
 ("Einstellungen", "", "", [("setting-" + k, v, MS + f"setting-{k}.png", MS + f"setting-{k}.png") for k, v in [("display", "Anzeige"), ("graphics", "Grafik"), ("audio", "Ton"), ("controls", "Steuerung"), ("comfort", "Komfort"), ("mouse", "Maus"), ("pad", "Gamepad"), ("keyboard", "Tastatur"), ("bindings", "Tastenbelegung"), ("restore", "Zurücksetzen")]]),
 ("Shop-Bühnen", "Hintergrund hinter dem ausgewählten Gegenstand.", "gross", [(k, v, f"assets/ui/alw/shop/{k}.png", f"assets/ui/alw/shop/{k}.png") for k, v in [("equipment-stage", "Ausrüstung"), ("industry-stage", "Versorgung")]])]
if STIL:
    G = [(t, x, "voll", [(k, n, None, V + f"ansichten/{k}.jpg") for k, n in ks]) for t, x, ks in S]
b = []
for titel, text, kl, karten in G:
    b.append(f'<section class="{kl}"><h2>{titel}</h2>' + (f"<p>{text}</p>" if text else "") + '<div class="karten">')
    for k, name, a, n in karten:
        a = neu("art/ui-grafik/vorschau/laden-vorher.jpg") if k == "laden" else alt(a)
        vor = f'<figure><img src="{a}" alt="{name} vorher"><figcaption>Vorher</figcaption></figure>' if a else ""
        b.append(f'<article data-id="{k}" data-name="{html.escape(name)}" class="{"hoch" if k == "versorgung" else ""}"><h3>{name}</h3><div class="paar">{vor}<figure><div class="neu"><img src="{neu(n)}" alt="{name} neu"></div><figcaption>{"Neu" if a else ""}</figcaption></figure></div><ol></ol><div class="wahl"><button type="button" data-w="passt" aria-pressed="false">Passt</button><button type="button" data-w="nochmal" aria-pressed="false">Nochmal</button></div><textarea rows="1" aria-label="Notiz zu {name}" placeholder="Notiz"></textarea></article>')
    b.append("</div></section>")
seite = (R / "tools/ui_art/durchsicht.vorlage.html").read_text(encoding="utf-8")
if STIL:
    seite = seite.replace("UI-Grafiken durchsehen", "UI im Stil des Hauptmenüs").replace("ui-durchsicht-1", "ui-stil-1").replace("Klick ins neue Bild setzt eine Markierung.", "Nachgebaute Ansichten aus den echten Bildern und Maßen, keine Spielfotos. Beispielwerte erfunden. Klick ins Bild setzt eine Markierung.").replace("Rückmeldung UI-Grafiken", "Rückmeldung UI im Hauptmenü-Stil")
OUT.write_text(seite.replace("<!--INHALT-->", "".join(b)), encoding="utf-8", newline="\n")
print(OUT, OUT.stat().st_size // 1024, "KiB")
