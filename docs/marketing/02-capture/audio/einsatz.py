"""E311 · Zuordnung der gestagten Dateien zu Quellschnitten und Spielereignissen.

Alle Zeilenangaben beziehen sich auf den in originale.py festgelegten Git-Stand.
Die kurzen Schlüssel hinter den Namen stammen aus den jeweiligen Projekt-Credits.
"""
from typing import NamedTuple


class Cue(NamedTuple):
    signal: str
    modus: str
    aktion: str
    beleg: str
    schnitte: str
    status: str = 'Schnitt'


LOOP, ONCE = 'Schleife', 'Einzelimpuls'
SUPPORT = 'examples/support/forest_session_'
PLANET = 'src/forest_planet/'
GLOBAL = PLANET + 'global_preview_audio.rs:15–44'
DIRECT = GLOBAL + ' + ' + PLANET + 'preview_audio.rs:19–36,233–234'
SEAT = PLANET + 'fleet/ufo_audio.rs:19–25,74–121'
WEATHER = SUPPORT + 'audio.rs:245–363 + src/studio/ambience/mod.rs:32–55,164–185'
ROBOT = SUPPORT + 'robot_audio.rs:22,48–116'
SUPPLY = SUPPORT + 'supply_audio.rs:25,160–203,244–245'
LAUNCH = SUPPORT + 'configured_fx.rs:14–37,344–375,468–519'


def cues():
    data = {}

    def add(bank, key, signal, mode, action, runtime, edits, status='Schnitt'):
        path = 'assets/' + ('studio/ambience' if bank == 'ambience' else 'audio/' + bank)
        path += '/' + key + '.wav'
        if path in data:
            raise ValueError(f'Doppelte Zuordnung {path}')
        data[path] = Cue(signal, mode, action, runtime, edits, status)

    for name, mode, action, keys in [
        ('atem', ONCE, 'Ein echter Atemstoß. Keine Dauerschleife.', 'breath blow'),
        ('feuerstock', ONCE, 'Ein Schlag von Feuerstein und Stahl.', 'chert steel striker arc'),
        ('feuerzeug', LOOP, 'Gehaltene Feuerzeugflamme nach einmaliger Zündung.', 'gas catch'),
        ('sturmfeuerzeug', LOOP, 'Gehaltenes Sturmfeuerzeug.', 'gas burn'),
        ('bunsenbrenner', LOOP, 'Aktiver Bunsenbrenner.', 'torch gas'),
        ('unkrautbrenner', LOOP, 'Aktiver einfacher Unkrautbrenner.', 'burn torch'),
        ('doppel_unkrautbrenner', LOOP, 'Aktiver Doppelbrenner.', 'burn torch gas'),
        ('flammenwerfer', LOOP, 'Aktiver Flammenwerfer.', 'burn torch wood gas'),
        ('grosser_flammenwerfer', LOOP, 'Großer Flammenwerfer oder arbeitendes Unimog-Gerät.',
         'burn torch wood gas'),
        ('lava_gun', LOOP, 'Aktive Lava-Gun oder arbeitendes Hovercraft-Gerät.',
         'boiling bubbles steam burn'),
    ]:
        vehicle = name in ('grosser_flammenwerfer', 'lava_gun')
        add('tools', name, 'Wärmequelle', mode, action, DIRECT + (' + ' + SEAT if vehicle else ''), keys)
    add('tools', 'feuerzeug_ignite', 'Zündung', ONCE,
        'Einmal beim Anzünden des Feuerzeugs, kein erneuter Impuls pro Wärmeschritt.',
        GLOBAL + ',542–543', 'striker lighter catch')
    add('tools', 'ice_hiss', 'Taukontakt', 'Hand Einzelimpuls / Fahrzeug Schleife',
        'Handwerkzeug nur bei neuer bestätigter Taufläche. Fahrzeug nur während realem Kontakt.',
        PLANET + 'preview_audio.rs:253–305 + ' + SEAT, 'melt steam')

    for name, action, keys in [
        ('lavawerfer', 'Start einer Lavakugel.', 'flare striker boiling torch'),
        ('plasmapistole', 'Aktivierung der Plasmapistole.', 'striker arc coil torch'),
        ('plasmagewehr', 'Aktivierung des Plasmagewehrs.', 'striker arc coil torch'),
        ('plasmawerfer', 'Start einer Plasmakugel.', 'striker arc coil torch flare'),
        ('impact_lava', 'Echter Aufprall der Lavakugel.', 'steel bubbles steam wood'),
        ('impact_plasma', 'Echter Kontakt von Plasmapistole oder Plasmagewehr.', 'chert arc wood steam'),
        ('impact_plasmaball', 'Echter Aufprall der Plasmakugel.', 'chert arc wood steam'),
    ]:
        impact = name.startswith('impact_')
        add('tools', name, 'Aufprall' if impact else 'Auslösung', ONCE, action, LAUNCH, keys)

    for name, action, keys in [
        ('focus', 'Fokuswechsel im Feldbuch, Entprellung beachten.', 'trigger tick latch'),
        ('activate', 'Bestätigte Navigation oder Bedienung.', 'toggle latch trigger tick'),
        ('back', 'Zurück oder Schließen wie in der echten Navigation.', 'eject reset tick latch'),
        ('reject', 'Tatsächlich abgewiesener Vorgang.', 'latch toggle eject trigger'),
        ('purchase', 'Bestätigter Kauf, keine einzelne Münze für beliebige Flächengewinne.',
         'trigger latch coin tick'),
        ('connection_error', 'Tatsächlicher Verbindungsfehler.', 'relay eject trigger reset toggle'),
    ]:
        add('menu', name, 'Feldbuch', ONCE, action, PLANET + 'global_session_audio.rs:207–264', keys)

    for name, signal, mode, action, runtime in [
        ('step_ice', 'Schritt', ONCE, 'Akzeptierter Bodenschritt auf Frost oder Schnee.', GLOBAL + ',619–646'),
        ('step_ground', 'Schritt', ONCE, 'Akzeptierter Bodenschritt auf freigelegtem Boden.', GLOBAL + ',619–646'),
        ('robot_small', 'Automation', LOOP, 'Solo, kleiner bezahlter Helfer in Bewegung oder bei bestätigter Arbeit in Hörweite.', ROBOT),
        ('robot_large', 'Automation', LOOP, 'Solo, großer bezahlter Helfer in Bewegung oder bei bestätigter Arbeit in Hörweite.', ROBOT),
        ('charge', 'Versorgung', LOOP, 'Am Speicher bei bestätigtem Ladefluss durch Solar, Fahrzeugversorgung oder Generator.', SUPPLY),
        ('gas', 'Versorgung', LOOP, 'Positiver Gasverbrauch am Anschluss oder Rohr. Kein Leerlauf. V19 mit Generator gesondert belegen.', SUPPLY),
        ('jetpack_ignite', 'Jetpack', ONCE, 'Neue Zündung bei bestätigtem Schub in der Luft.', SUPPORT + 'jetpack.rs:19,328–359'),
        ('jetpack_thrust', 'Jetpack', LOOP, 'Nur bei bestätigtem Schub in der Luft.', SUPPORT + 'jetpack.rs:19,328–359'),
        ('jetpack_cool', 'Jetpack', ONCE, 'Tatsächliches Abschalten nach Schub.', SUPPORT + 'jetpack.rs:19,328–359'),
    ]:
        add('world', name, signal, mode, action, runtime, '@world')

    add('ice_layers', 'forest_wind', 'Umgebung', LOOP,
        'Kurzer Waldwind bei ausbleibender Wetterebene. Nie mit aktivem Wettermix verdoppeln.',
        GLOBAL + ' + ' + SUPPORT + 'audio.rs:654–656', 'trees leaves')
    for index, key in enumerate(('bird', 'robin', 'call')):
        add('ice_layers', f'forest_call_{index}', 'Vogelruf', ONCE,
            'Einzelner Ruf bei ruhigem Tageslicht zu Fuß im Freien in der Nähe aufgetauter Kronen.',
            SUPPORT + 'audio.rs:277–319,665–675 + src/studio/ambience/mod.rs:9–13', key)
    add('biomes', 'riparian_trickle', 'Wasser', LOOP,
        'Tatsächlich lokal aufgetautes Seeufer oder Feuchtgebiet im Freien. Kein allgemeiner Tauklang.',
        SUPPORT + 'audio.rs:185–216,325–347', 'swale')

    for name, action, keys in [
        ('ice_wind', 'Bestätigtes Wetter im Freien. An Wind, Sturm, Schutz und Wald koppeln.',
         'gust wind world:wind world:vent'),
        ('ice_storm', 'Nur während der entsprechenden Sturmphase.', 'howl wind gust'),
        ('hangar_air', 'Bei bestätigtem Schutz im Wettermodell, keine bloße Nähe zu einem Haus.', 'vent'),
        ('released_forest', 'Bei tatsächlich freigegebenen, sichtbaren Baumkronen in der Nähe.',
         'trees leaves ice_layers:trees ice_layers:leaves'),
    ]:
        add('ambience', name, 'Wetter', LOOP, action, WEATHER, keys)

    for vehicle, display, keys in [
        ('road/g_klasse', 'G-Klasse', 'v8 tick rev'),
        ('road/unimog', 'Unimog', 'tick diesel rev'),
        ('air/cessna', 'Cessna', 'prop fuselage'),
        ('air/hovercraft', 'Hovercraft', 'cushion fan'),
    ]:
        for state, load in [('idle', 'Leerlauf'), ('load', 'Last')]:
            for view, perspective in [('cabin', 'lokales Cockpit'), ('outside', 'Außenperspektive')]:
                add('engines', f'{vehicle}_{state}_{view}', 'Fahrzeugmotor', LOOP,
                    f'{display}, {load}, {perspective}. Lastwechsel nur mit realer Bewegung. Kein Gangsignal.',
                    SEAT + ' + ' + PLANET + 'fleet/audio.rs', keys)

    for name, mode, action, runtime in [
        ('burner', LOOP, 'Alte Vorschau. Die aktuelle Sitzung nutzt die genaue Werkzeug-ID.',
         'examples/forest_planet_play.rs:597'),
        ('wind', LOOP, 'Produktionsanteil von ice_wind.wav. Keine eigene Stimme im Feldbuch.',
         'tools/studio/ambience/generate.py:78'),
        ('motion_reserve', ONCE, 'Studiowarnung. Kein belegter Reserveimpuls der aktuellen Sitzung.',
         'src/studio/ambience/mod.rs:8 + examples/studio_e180.rs:478'),
    ]:
        add('world', name, 'Begleitdatei', mode, action, runtime, '@world', 'Nur Quellbeleg')
    add('ice_layers', 'step_schnee', 'Begleitdatei', ONCE,
        'Frühere Vorschau. Die aktuelle Sitzung verwendet world/step_ice.wav.',
        PLANET + 'preview_local_footsteps.rs:561 + ' + GLOBAL,
        'boot_d boot_a crust_d', 'Nur Quellbeleg')

    for name, action in [('hover', 'Schweben'), ('flight', 'Flug'), ('beam', 'Strahl')]:
        source = 'hum ray' + (' engines:turbine engines:cushion engines:relay' if name != 'beam' else '')
        add('waldflotte', 'ufo_' + name, 'Untertasse', LOOP,
            action + '. Keine gesonderte Werbe- und WAV-Weitergabefreigabe der beiden Session-Takes im Pin.',
            SEAT + ' + tools/studio/fleet_audio/render.py', source, 'Rechte offen')
    return data
