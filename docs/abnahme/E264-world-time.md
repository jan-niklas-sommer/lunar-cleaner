# E264/E249 – bestätigte feste Weltzeit (Quellstand)

E249-Transport host_tick ist ein Pose-/Frame-Zähler und kein Weltzeittakt.
ForestEconomy.clock_s ist nur lokaler Cooldown, Frost-Source-Sequence ist nur
eine Ereignisfolge. Keine dieser Größen wird als Wetterphase ausgegeben.

GlobalWorldTime::fresh(profile) ausschließlich für tatsächlich neue
Session; restore(profile,snapshot) nur aus versioniert validiertem
Checkpoint. advance_confirmed(frame, simulated_dt_s) einmal nach dem einen
erfolgreichen Autoritätsframe. Serielle Frame-ID getrennt von tatsächlichen
30-Hz completed phase ticks; Bruchbits bleiben erhalten. Pause mit real
dt=0 verschiebt keine Phase; mehrere echte Subticks können dieselbe
Wetterphase haben, sind aber unterschiedliche bestätigte Statistikframes.
Ungültige Folge, Zeit oder Rücklauf wird abgewiesen. Keine Uhr aus Systemzeit.

E249 extended envelope muss Snapshot, Profil und exakten bestehenden
WorldIdentity-/Quellfrontier gemeinsam validieren und beim Überschreiben
WorldTimeSnapshot::validate_successor prüfen, auch wenn keine neue Schneefläche
gebucht wurde. Historische V1/V2-Slots ohne Zeit erhalten keine erfundene Phase.
Dev1 Session-Owner soll nur das tatsächlich bestätigte simulated_dt_s aus
bestehendem Runtime-Tick übergeben; Gast erhält autorisierte monotone
Zeitdaten mit gleicher Welt-/Bindungs-/Quellidentität auf demselben Transport.
E264 liest phase_tick/WORLD_TICK_HZ, E269 confirmed_frame und echtes dt_s.
Keine eigene native Uhr, kein Wetterzustand, keine Spielstandsdatei.
Regressionsquelle geschrieben, keine Tests/Builds ausgeführt.
