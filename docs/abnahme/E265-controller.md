# E265 – Controller im echten Forest-Feldbuch (Quellstand)

Opt-in ausschließlich bei ForestBookAccess; die alte Studio-Vorschau behält
ihren bisherigen Pfad. D-Pad auf/ab navigiert durch vorhandene native
TabIndex/Fokus-Ziele (keine deaktivierten Aktionen), South löst denselben
Bevy-Activate-Aufruf wie vorhandene UI aus, East zurück oder echtes Resume.
Busy/hidden verhindert Menüaktionen; kein polles Gameplay oder zweiter
Maus-/Tastaturpfad. Focus-Recovery bei aktuell deaktiviertem Live-Button.
Nur einer der tatsächlich bedienten Controller wird pro Frame ausgewählt.
Textfelder bleiben echte Fokusziele, kein erfundener Bildschirmtastatur-
oder Join-Datei-Shortcut. Der zentrale Spiel-Controller und Map-Controller
müssen getrennt an dieselbe native Autorität gebunden werden; kein Controller
wird als gameplay-abgenommen behauptet. Regression geschrieben, kein
Test/Build ausgeführt.

Statische QA: Controller-Menü nur bei echtem fokussiertem PrimaryWindow; keine Hintergrund-Aktivierungen. Pinned Bevy APIs geprüft, keine Ausführung.
