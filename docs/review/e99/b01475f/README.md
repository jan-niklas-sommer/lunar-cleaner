# E99 Native Ursachennachweis b01475f

Frozen native game `b01475f`, EXE SHA256 `9414F781A2E0858DFDCFADC1996BD6CC833315FD989598A3AFBF3684E1F6CC34`, Seed42, Solo volume review. Scanner 900 Frames Exit0, p50 13.308 ms p95 13.943 ms; Breath 1100 Frames Exit0 p50 13.258 ms p95 20.904 ms (mit 133 tatsächlichen nativen Sequenzaufnahmen). Original-Screenshots unverändert, kompakte vierteilige Sequenzübersicht aus echten Frames. Kein isolierter GPU-Pass-Timer.

## Tatsächlich dargestellter Scanner

Der opt-in `REVIEW E99 LIVE scanner` prüft die Bevy-Kamera über `viewport_to_world`, reale sichtbare ECS Mesh-Handles und `GlobalTransform` (f32), wirkliche Dreiecks-Vorderseiten und tatsächlichen autoritativen Tiefenwert. Kein idealisierter Ersatzmesh. Frame720: 922 sichtbare eindeutige Feld- und 64 exakte Kachelbesitzer, keine doppelten, ein verstecktes Feld, kein aktiver Swap, dirty=0, maximale Render-Ankerabweichung 0.0000817 m. Die weißen Dreiecksspitzen liegen tatsächlich auf senkrechten 2.5cm-Stufen derselben exakten Schneewand zwischen 5412 und 4984mm Eisrest (428mm natürliches E96-Makroschichtprofil); keine Überlagerung, kein Sternenspalt. Das schräge weiße Zipper-Muster ist dennoch optisch störend.

Dunkler Strich und weiß/blauer Fleck: tatsächliche technische Übergangsfläche (`UV0.y=1000000`) bei lokalem x27.2m, genaue Pixel 310/382, 815/573 und 869/593. Radiusfehler gegen reale Kolonne etwa -0.012, -0.152, +0.260m. Diese Fläche entstand durch den unrefined coarse chord über tatsächlichem Schichtwechsel. Nicht als reale Stufe entschuldigen. Abhilfe 233f70a: begrenztes echtes gestuftes Randprofil mit passenden 2.5cm Kanten und tiefenabhängiger physikalischer Normalenglättung; neuer CPU-/GPU-Nachtest nötig. Kein Deckel und keine Änderung autoritativer Schichten.

## Normales Atemloch (kein Beschleuniger)

Echte ungeöffnete 60mm-Startereisschicht, Fußposition 25m vom Heimatstützpunkt, reguläre Atem-Reichweite 0.5m, Ziel 0.3m davor. Review stellt nur die Ausgangsposition; gehaltene `UseTool`-Aktion geht über normalen Outbox/Host/BreathPlugin. Keine zusätzlichen Wärmewerte oder Geld, keine erfundenen Patches. Nach 8s Halten und Loslassen tatsächlicher Abtrag 0.00058000m³ = 0.58 L, 0.019500 Erlös, 60mm echte Zieltiefe, aktiver Atem und detailbereites sichtbares Mesh nachgewiesen. In `breath.png` kleiner klarer Löchereindruck, Scanner zeigt freien Boden. Die 133 Screenshot-Frames folgen realem normalem Renderloop; die vier gezeigten Frames sind keine nachgebaute Szene. Die echte physische Maus wurde nicht bewegt, sondern die reguläre Host-Eingabe per Review-Fixture gesendet.

E99 bleibt wegen des technisch nachgewiesenen Scanner-Übergangs bis zur Nachprobe offen.
