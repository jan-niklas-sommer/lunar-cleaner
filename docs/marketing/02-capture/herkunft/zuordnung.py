"""Redaktionelle Zuordnung für die interne Bildquellenprüfung, E311.

Jede Gruppe nennt Quellpräfix, Herkunft laut Projekt, Belegart und Textquellen.
Die erste passende Gruppe gewinnt. Aus dem Vorhandensein einer Datei folgt
kein Bildbeleg. Ausschließlich SICHTUNG weist eine beobachtete Familie nach.
"""

K = "art/claude-cozy/"
V = "art/vegetation/"
M = "assets/models/"
C = "assets/studio/cozy/"
D = "docs/studio/cozy/"
F = "src/forest_planet/"
T = K + "texturen/README.md"
I = K + "infrastructure/README.md"
G = K + "figur/README.md"
A = "docs/abnahme/E286-tree-provenance.md"
Y = "assets/models/registry/README.md"
J = K + "villages/README.md"


def wald(name):
    return [V + name + "/manifest.json", V + name + "/README.md"]


GRUPPEN = {
    "parka": (M + "player/", "Orange für den Host, Violett für den Gast. Eigene Parkas, Hände und PBR-Texturen. Körper und Sitzvarianten teilen sich die Materialbilder.", "Projekt",
              [M + "player/README.md", G, T, F + "global_player_avatar.rs"]),
    "figur-quelle": (K + "figur/", "Prozedurale Autorenfassungen der Figuren. Die Spielansicht lädt models/player/.", "Projekt", [G, M + "player/README.md"]),
    "heim": (K + "infrastructure/base/", "Eigene Wohnbasis samt Ausstattung und Feuerknoten. Gebäudemodell und Tier sind getrennte Szenen.", "Projekt",
             [I, T, F + "global_homebase.rs", F + "homebase_life.rs"]),
    "katze": (K + "tiere/", "Eine rote Hauskatze, ein Weidenkörbchen. Eigene Geometrie, Farben an den Eckpunkten, keine Fremdtexturen.", "Projekt",
              [K + "tiere/README.md", F + "homebase_life.rs"]),
    "kamin": (K + "effekte/kaminfeuer.png", "Eigener Kaminatlas der Wohnbasis.", "Projekt", [K + "effekte/README.md", F + "homebase_life.rs"]),
    "dorfhaus": (K + "villages/haeuser/", "Sechs eigene Blockhäuser mit separater Schnee- und Eishaut, drei Detailstufen je Paar.", "Projekt",
                 [J, T, F + "preview_local_frost.rs"]),
    "nebenbau": (K + "villages/nebengebaeude/", "Eigene Scheune und eigener Schuppen mit separater Frosthaut.", "Projekt", [J, T]),
    "dorfdetail": (K + "villages/", "Prozedural erzeugte Dorfdetails und zugehörige Frostteile.", "Projekt", [J, T]),
    "struktur": (K + "infrastructure/", "Eigene Versorgungs- und Ausstattungsvarianten. Enthält weitere Spieler- und Roboterdateien ohne Sichtnachweis.", "Projekt", [I, T]),
    "oberflaeche": (K + "texturen/", "Projektintern gemalte Materialbilder. Bei v19 und frost19 auch die gesondert abgelegten 15 HD-Baumtexturen.", "Projekt", [T]),
    "baum-hd": (K + "nature/", "Eigene Reliefgeometrie des gesonderten 18:23-Baumstands. In den Vergleichsbänken v19 und frost19.", "Projekt",
                [K + "nature/README.md", T, A]),
    "nadel": (V + "conifers/", "Fünf prozedurale Nadelbaumfamilien. Quellen und generierte Ergebnisse laut lokalem Manifest.", "CC0-1.0", wald("conifers")),
    "laub": (V + "trees/", "Acht prozedurale Baumfamilien. Der Lizenzwert lautet Project-original.", "Projekt", wald("trees")),
    "pilze": (V + "fungi/", "Sechs eigene Pilzfamilien ohne externe Modelle oder Texturen.", "CC0-1.0", wald("fungi")),
    "felsen": (V + "rocks-deadwood/", "Zehn eigene Fels- und Totholzfamilien.", "CC0-1.0", wald("rocks-deadwood")),
    "strauch": (V + "shrub-flower/", "Sechs eigene Strauch- und Blütenfamilien. Manifest mit original_art=true.", "Projekt", wald("shrub-flower")),
    "bodendecker": (V + "groundcover/", "Neun eigene Bodendeckerfamilien aus deterministischer Geometrie.", "Projekt", wald("groundcover")),
    "boden": ("assets/forest_preview/", "Schnee, Boden, Wasser, Eishaut und Materialreaktionen im Waldplanet-Renderer. Kein eigener Lizenztext für die einzelnen Shader gefunden.", "Projektcode",
              ["assets/forest_preview/global_ground.wesl", "assets/forest_preview/global_snow.wesl", "assets/forest_preview/local_frost.wesl"]),
    "himmel": (("assets/studio/e169/", "assets/studio/skybox-probe/"), "Originaler Himmel und Wolkenrelief. Die Belege unterscheiden Darstellungsstufen. Das Bild allein bestimmt den verwendeten Shader nicht.", "Projekt",
               ["assets/studio/e169/README.md", "docs/studio/skybox-probe/README.md"]),
    "wetter": (("assets/studio/e176/", "assets/studio/e177/"), "Niederschlag und Reifmaske. Die Quellen beschreiben technische Einbindung und eigene Shader.", "Projekt",
               ["assets/studio/e176/README.md", "docs/studio/e177/README.md"]),
    "schrift": ("assets/fonts/", "Fira Sans Regular/Bold und Fira Mono Medium. Mozilla Foundation und Telefónica S.A., bevy_feathers 0.20.0. Sans ist für HUD und Buch belegt. Mono nur im Bestand.", "SIL OFL 1.1",
                ["assets/fonts/QUELLE.md", "assets/fonts/FiraSans-License.txt", "assets/fonts/FiraMono-License.txt", "src/studio/cozy_menu/mod.rs", "src/studio/cozy_hud/mod.rs"]),
    "feldbuch": (C + "menus/", "Eigene Feldbuchgrafiken. Das Maskottchen stammt aus der E149-Familie. Beschriftung mit Fira Sans.", "Projekt",
                 [D + "menus/README.md", "assets/ui/svg/heater/CREDITS.md", "src/studio/cozy_menu/mod.rs"]),
    "hud": (C + "hud/", "Feldtasche, Zielpunkt, Geld, Werkzeug und Funk. Editierbare Projekt-SVG und lokaler Rasterexport. Eigener Lizenztext für das HUD fehlt.", "Projekt",
            [D + "hud/README.md", C + "hud/source/render.py", "src/studio/cozy_hud/mod.rs", F + "global_cozy_hud.rs"]),
    "symbol": (C + "icons/", "Eigene Feldbuchzeichnungen und Geräteplatten aus den E146-, E147- und E149-Quellen.", "Projekt",
               [D + "icons/README.md", "assets/ui/svg/equipment/README.md", "assets/ui/svg/heater/CREDITS.md", F + "global_cozy_hud.rs"]),
    "katalog": ("assets/ui/catalog/", "Projektprojektion des Jetpacks. Separater Katalogeintrag in der Bank.", "Projekt", ["assets/ui/catalog/QUELLE.md"]),
    "geraet": (M + "e226/", "Dreizehn eigene markenfreie Werkzeugmodelle. Atem besitzt kein Handgerät.", "Projekt",
               ["art/werkzeuge/README.md", M + "e226/README.md", F + "tool_vfx/mount.rs"]),
    "werkzeug-vfx": ("assets/tool_vfx/", "Projektgeometrie und Shader. Der alte Kachelatlas hat zeilenweise verschiedene Projektvermerke und liegt zur Reproduktion bei.", "Gemischt",
                      ["assets/tool_vfx/QUELLE.md"]),
    "effekt": (K + "effekte/", "Eigene prozedurale Effekte als einzelne Atlanten.", "Projekt", [K + "effekte/README.md"]),
    "roboter": (M + "bots/arbeitsroboter/", "Kleiner und großer Heizroboter, jeweils drei sichtbare Gelenkmodelle. Geometrie, Profile, Bewegung und Farbgebung für das Projekt erstellt.", "Projekt",
                ["art/robot-visual-upgrade/README.md", "examples/support/robot_visuals.rs", "examples/support/forest_session_robots.rs"]),
    "kontakt": (M + "bots/", "Dot/Astra. Ursprüngliche Kontaktmodelle beider Roboter, getrennt von den sichtbaren Gelenkmodellen.", "Projekt",
                [M + "bots/README.md", Y, "examples/support/forest_session_robots.rs", F + "robot_contact_plane.rs"]),
    "wagen": (M + "waldflotte/front/gelaendewagen_", "Waldflotte, erste Transportstufe. Markenfreie Projektform, Proportionen nur anhand einer Vorschau studiert. Spielbezeichnung extern gesondert prüfen.", "Projekt",
              ["art/gelaendewagen/README.md", "art/waldflotte/front/build.py", F + "fleet/art.rs", "assets/balancing.toml"]),
    "weitere-flotte": (M + "waldflotte/", "Weitere vier Fahrzeugstufen. Modellpfade geprüft. Vor einer Bildauswahl einzeln auf Herkunft, Marken und Darstellung prüfen.", "Offen",
                       [F + "fleet/art.rs", "art/waldflotte/front/build.py"]),
    "versorgung": (M + "supply/", "Das Verzeichnis nennt Dot/Astra und Projektbedingungen. Für spätere Ergänzungen ist die Einzelzuordnung vor Nutzung offen.", "Offen",
                   [M + "supply/README.md", Y]),
    "material": (("assets/materials/trims/", "assets/shaders/"), "Eigene Projekt-Trims und Verschleißshader. Kein separater Nachweis zum sichtbaren Anteil.", "Projekt",
                 ["assets/materials/trims/common/README.md", "assets/materials/trims/tech/README.md"]),
    "funde": (K + "discoveries/", "Eigene prozedurale Fundstücke.", "Projekt", [K + "discoveries/README.md", T]),
    "marken": (K + "landmarks/", "Eigene geologische Formationen.", "Projekt", [K + "landmarks/README.md", T]),
    "wueste": ("assets/forest/desert/", "Kaktus und Steinbogen als Projektgeometrie. Eigener Geltungsbereich der Modellquellen.", "CC0-1.0", ["art/desert/README.md"]),
    "ton": (("assets/audio/", "assets/studio/ambience/"), "Kein Bildinhalt. Für den Einsatz gilt der getrennte Audiokatalog.", "Separat", []),
    "steuerung": (("assets/balancing.toml", "assets/forest-gas-generator.toml"), "Laufzeitparameter ohne eigene Bilddatei.", "Parameter", []),
}

# Take, Frame, Bank, Motivgruppen, Einsatzbereich und bei Sichtung erkennbares Motiv.
# Keine Zuordnung einzelner GPU-Pixel zu einer bestimmten Detailstufe.
SICHTUNG = [
    ("zwei02-host", 474, "wald", "boden", "Referenz", "Ruhende Schneefläche im Hochformat, ein Takt vor dem gemeinsamen Start."),
    ("zwei02-host", 516, "wald", "boden", "Referenz", "Erste freigelegte Stelle im gleichen Hochformat."),
    ("zwei03-host", 480, "wald", "boden", "Referenz", "Schnee im Abendlicht, ein Takt vor dem gemeinsamen Start."),
    ("zwei03-host", 520, "wald", "boden", "Referenz", "Erste freigelegte Stelle in der Queransicht."),
    ("zwei05-guest", 294, "wald", "boden", "Referenz", "Blick der zweiten Person auf die Schneedecke, ein Takt vor dem gemeinsamen Start."),
    ("zwei05-guest", 341, "wald", "boden", "Referenz", "Freigelegte Bodenstelle aus Gastperspektive."),
    ("zwei02-host", 1128, "wald", "parka", "E314", "Die Hostkamera sieht den violetten Parka des Gastes."),
    ("zwei02-guest", 942, "wald", "parka dorfhaus", "E314", "Die Gastkamera sieht den orangefarbenen Host vor einem Blockhaus."),
    ("zwei02-host", 1311, "wald", "parka", "E319", "Der Gast steht vor einer verschneiten Holzwand."),
    ("zwei02-guest", 1125, "wald", "parka", "E319", "Der Host steht zwischen Bäumen und einem Holzgebäude."),
    ("zwei03-host", 1110, "wald", "parka", "Rohsicht", "Violetter Parka von der Seite, Querformat im Abendlicht."),
    ("zwei03-guest", 940, "wald", "parka dorfhaus", "Rohsicht", "Orangefarbener Host vor zwei Häusern, Querformat."),
    ("ast04", 294, "wald", "boden", "E312", "Schneelast und langer einzelner Zapfen am Zweig vor dem ersten Treffer."),
    ("ast04", 299, "wald", "boden", "E312", "Nahansicht des verschneiten Zweigs, kürzerer Zapfen. Art und Detailstufe des Baums bleiben offen."),
    ("ast04", 387, "wald", "boden", "E312", "Grüner Rand unter der verbliebenen Schneeschicht, Fernwald dahinter."),
    ("dach03", 225, "wald", "nebenbau oberflaeche", "E312", "Zwei Zapfen vor einem warm leuchtenden Fenster. Der Schuppen liegt dem späteren Kontakt am nächsten."),
    ("dach03", 268, "wald", "nebenbau oberflaeche", "E312", "Das Fenster nach den beiden Treffern an der Gebäudehülle."),
    ("fund02", 454, "wald", "pilze boden", "E313", "Einzelner heller Pilz am verschneiten Hang. Unterart offen."),
    ("atem01", 982, "wald", "feldbuch symbol schrift", "Rohsicht", "Die Werkbank zeigt Atem als Besitz."),
    ("atem01", 1047, "wald", "feldbuch symbol schrift", "Rohsicht", "Feuerstein und Stahl steht mit Kaufoption im Feldbuch."),
    ("atem01", 1178, "wald", "hud schrift symbol", "Rohsicht", "Geld, Meldung, Instrument und Werkzeug am Bildrand nach dem Kauf."),
    ("eisern08", 121, "bots", "feldbuch symbol schrift", "Rohsicht", "Sturmfeuerzeug mit Preis vor dem Kauf im zweiten Profil."),
    ("eisern08", 259, "bots", "hud symbol schrift boden himmel", "Rohsicht", "Geld, Werkzeug und Meldung am Bildrand vor Holzwand, Schnee und Himmel."),
    ("cat-wash-p02", 419, "home", "katze heim", "E316-05", "Die rote Katze putzt sich vor den Stühlen. Interne Wohnraumstudie."),
    ("cat-fire-p02", 390, "home", "katze heim kamin", "E316-05", "Rückenansicht vor dem offenen Kamin. Interne Wohnraumstudie."),
    ("giebel02", 720, "wald", "dorfhaus nadel boden", "E316-06", "Giebel und Hang. Die Kameramarke weist auf die Fischerhütte."),
    ("birke02", 562, "wald", "nadel boden", "Rohsicht", "Hoher Nadelbaum und verschneite Baumgruppe im Hintergrund."),
    ("heimfilm", 859, "wald", "dorfhaus nadel boden", "Rohsicht", "Zwei Blockhäuser, Schatten und Baumgruppe in der Queransicht."),
]
