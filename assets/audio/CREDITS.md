# Lunex · Klangquellen und Lizenzen

Die Klangpakete menu/, tools/, world/ und rewards/ bestehen ausschließlich aus
selbst für dieses Projekt prozedural erzeugten, nichtmusikalischen
Klangwirkungen. Der reproduzierbare Generator ist generate_sfx.py (Python
Standardbibliothek, deterministische Zufallskeime). Keine Samples, Aufnahmen,
Musikstücke, fremde Spielsounds oder Stimmen wurden verwendet. Die erzeugten
PCM16-WAVs dürfen im Projekt genutzt, angepasst und weitergegeben werden
(CC0-1.0, soweit eigene Rechte an der generierten Ausgabe bestehen).

Die mechanischen Motorquellen in engines/ sind separat dokumentiert; siehe
engines/CREDITS.md und den gepinnten MIT-Firing-Order-Prüfstand im Projekt.
Die Mischhörproben engines/probes/ nutzen ausschließlich diese Projekt-WAVs.

## Lokale Schnittstelle E48–E51/E55/E67

- `audio::events::AudioEvents`: optionale rein lokale UI-/Bewegungssignale.
  Menüs und Shop liefern ihre bestätigten UI-Signale über `UiSignals`; Step,
  Jump und Land primär über die replizierten Bewegungszähler. Die Welt
  erzeugt ihre Klänge aus TickHits, TickThaw und replizierten Zuständen.
- `audio::mixer::AudioRequests::one_shot(path,bus,pos,gain,pitch)` spielt
  einmal, `looping(key,path,bus,pos,gain,pitch)` aktualisiert eine eindeutige
  Objekt-/Schichtquelle, `stop(key)` blendet sie aus. Pos ist optionaler
  absoluter f64-Punkt in Metern; None ist eine örtliche, nicht räumliche Quelle.
  Pfade relativ zu assets/, WAV PCM (mono/stereo wird für räumliche Wiedergabe
  zu Mono gewandelt). Gain 0…1, Pitch 0.35…3.8.
- Loops regelmäßig auffrischen. Nach ca. 0.28 s ohne Update verblassen sie,
  nach Rundenende/Neuaufbau werden Weltquellen unmittelbar freigegeben.
- Master/UI/Welt/Werkzeuge/Maschinen/Umgebung stammen aus lokalen Preferences,
  werden nicht per Koop geteilt; 0 schaltet den jeweiligen Bereich ohne
  Neubau stumm. Die Regler werden jedes Update auf laufende und neue Sinks
  angewendet. Bus-Budget linear 0.29/0.28/0.25/0.12; maximal 6/12/16/6
  gleichzeitige Stimmen, Restplätze für kurze Signale. Entfernte Quellen
  werden nach Sichtabstand priorisiert; Bevy SpatialSink liefert Stereoortung.
- Motoren laden original gerenderte PCM-Loops einmal in den Assetcache,
  nicht im Audiocallback. Gameparameter editierbar in engines/mix.toml.
  Keine Audiopakete im Netz; Snapshot-/RoundSetup-Reset verhindert alte
  Impulse und Quellen.

## Jetpack (E84)

Drei weitere vollständig selbst synthetisierte, nichtmusikalische WAVs unter
world/jetpack_*.wav, reproduzierbar mit generate_jetpack_sfx.py; CC0-1.0 wie
die übrigen originalen SFX. Start, Leerlaufschub und Abkühlung sind keine
Musik. Pegel und Ortung folgen bestätigter Spielerleistung im Tools-Bus.
Keine fremden Aufnahmen oder Samples.