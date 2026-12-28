# Waldflotte · Klang der Untertasse

Für E285 am 28.12.2026 mit OpenAI Sound erzeugte Originaleffekte. Die Session enthält nur Geräusche, keine Musik, Stimmen oder Filmausschnitte. Der Mix verwendet kurze, verschieden schnell abgespielte Ausschnitte der beiden Takes.

| Aufnahme der Session | Länge | SHA-256 des Eingangs |
| --- | ---: | --- |
| `ufo-hover.wav` | 12 s | `6beb050c6f452a3cc5962ff91d4092783a62730ed042229349fcf8659d89c8d1` |
| `ufo-beam.wav` | 10 s | `c428567ea4ad8b8dee91a466a415283c17f34cf2a0c570ae72e986ace1eeec64` |

Den Luftanteil liefern die vorhandenen Projektaufnahmen `engines/plasma/raumschiff_hover_outside.wav` und `engines/plasma/raumschiff_flight_outside.wav`. Die [Motorbank](../engines/CREDITS.md) dokumentiert die Firing-Order-Simulation von Meenic ([MIT](../../../tools/firing_order/upstream/LICENSE)) und die Turbinenaufnahme von qubodup unter CC0 1.0. Die [Werkzeugbank](../tools/CREDITS.md) dokumentiert die separaten Geräte- und Kontaktgeräusche.

[Export](../../../tools/studio/fleet_audio/render.py) mit Python und NumPy aus dem Projektstamm über `python -B tools/studio/fleet_audio/render.py --sources PFAD_ZUR_SESSION`. Der Export benötigt die beiden oben aufgeführten WAV-Originale in 48 kHz PCM16. Das Spiel lädt nur die fertig bearbeiteten drei Mono-Schleifen.
