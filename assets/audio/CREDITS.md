# Eisplanet · Geräusche und Quellen

Die vierte Hörfassung kombiniert eigene Fourier-Synthese, echte Geräuschaufnahmen und den Firing-Order-Prüfstand. Die 61 verschiedenen Feldaufnahmen sind unter [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) veröffentlicht. Die eigenen erzeugten Spielgeräusche stehen unter CC0 1.0, soweit eigene Rechte daran bestehen. Die Rechte der Programme sind separat dokumentiert. Die Generatoren enthalten keine Musik.

| Paket | Umfang | Dokumentation |
| --- | ---: | --- |
| Heizen, Schießen und Treffer | 19 | [Werkzeuge](tools/CREDITS.md) |
| Bewegung, Antrieb, Versorgung und Warnungen | 20 | [Welt](world/CREDITS.md) |
| Schalter und Rückmeldungen | 6 | [Menü](menu/CREDITS.md) |
| Abschlüsse | 3 | [Belohnungen](rewards/CREDITS.md) |
| Eis, Schritte und Wald | 44 | [Material](ice_layers/README.md) |
| Motoren und Gangwechsel | 108 | [Fahrzeuge](engines/CREDITS.md) |
| Simulierte Fahrproben | 6 | [Fahrzeuge](engines/CREDITS.md) |
| Eiswind, Hangar, Wald und Sturm | 4 | [Umgebungen](../studio/ambience/CREDITS.md) |

## Offline neu erzeugen

Die folgenden Befehle laufen vom Projektstamm aus. Python mit NumPy erzeugt die Audiobanken. Der Motorprüfstand benötigt zusätzlich MinGW g++ und PowerShell unter Windows. Die vier langen Umgebungen verwenden die fertigen kürzeren Windaufnahmen. Die mitgelieferten Quellausschnitte sind nur für die Produktion erforderlich.

```powershell
python -B assets/audio/generate_sfx.py
python -B assets/audio/ice_layers/generate_ice_layers.py
python -B tools/studio/ambience/generate.py
./tools/firing_order/render.ps1
```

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
