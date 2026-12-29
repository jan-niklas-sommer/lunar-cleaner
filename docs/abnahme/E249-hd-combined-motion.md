# E249 V17 – ein Host-Bewegungstakt, echte Fahrzeug-/Jetpack-Quelle (M1)

Quellstand, keine lokalen Builds, Tests oder GPU-Pruefungen.

- Der bisherige Host-Seat-Gate neutralisierte zwar Eingabe, simulierte aber
  weiterhin die geparkte Fussfigur einschliesslich Boden/Gefalle/Gravitation.
  V17 besitzt jetzt einen eigenen tatsaechlichen nativen Driver-/Pack-Pfad.
  `GlobalGameplayRuntime::suspended_host_movement` liefert nur die bereits
  vorhandene begrenzte Owner-Zeitpartition. Keine Fussbewegung, kein
  zweiter Runtime-/Economy-Takt und kein Tool- oder Shop-Dispatch daraus.
  Der bestehende Host `tick_routed_observed` verarbeitet denselben einen
  Transport-/Frost-/Wallet-Takt und die aktuellen Guest-Ereignisse. Beim
  echten Seat sind lokale Toolangebote und zuvor lokale konfigurierte
  Due-Aktionen gesperrt; kein geparkter BodyPose als Fahrer oder Remote-
  Kamera. V16 und historische Nicht-V17-Pfade bleiben unveraendert.
- `GlobalSessionControls::tick_scene_with_verified_combined_motion` fordert
  bei tatsaechlich belegtem Seat einen `HdCombinedDriverWitness` aus dem
  aktuellen realen nativen mechanischen Chassis. Dieser liefert nur die
  aktuelle Koerperrichtung. Guest-Nahbereich/Spawn/Host-Scene-Filter nutzen
  diese Richtung statt eines erfundenen Fahrerfusses. Foot und Jetpack
  behalten ihre echte post-movement-Koerperrichtung. Der alte kombinierte
  Fuss-Wrapper darf den Driver nicht ohne diesen Nachweis ticken.
- `ExtendedSessionOwner::jetpack_step` und `purchase_local_jetpack` koennen
  bei exakt selektiertem, freigegebenem V17-Host die vorhandene lokale
  bezahlte Reserve aus demselben Owner benutzen. Der echte Schritt prueft
  Epoch/Profile/letzten bestaetigten Frame; kein Guest bekommt Reserve,
  keinen Pack-Lift oder eine eigene Uhr. Native muss die tatsaechlich
  erlaubte Shop-/Scene-/Held-Gate und den belegten Seat pruefen. Kein Pack
  beim echten Fahrer; die bestehenden Solo-Pfade bleiben erhalten.
- Die Host-Movement-only-Schleife benutzt genau denselben vorhandenen
  `GlobalMovement::step_with_sweep_jetpack` und echte Substep-Reserve. Bei
  spaeterem Fehler bleiben akzeptierte vorangegangene Bewegung und
  verbrauchte Reserve erhalten; der Owner wird als fehlerhaft behandelt
  und keine weitere lokale/Guest-Heat-Freigabe entsteht daraus. Kein
  zweiter Heat- oder Economy-Takt im Movement-only-Pfad.
- `HostPeerBodyRead` ist eine echte aktuelle Host-eigene Bewegungspose:
  Welt, Source, Clock, Owner-Frame und tatsaechlicher simulierter Host-Tick
  mit vollstaendiger authentifizierter Peer-Bindung. `matches(bridge,
  controls)` prueft den aktuellen exakten Snapshot erneut; kein Peer ist
  explizit nur dann None, wenn wirklich keine aktuelle Bindung vorliegt.
  Neuer noch nicht in diesem Tick simulierter Peer ergibt nicht Clear.
  Native muss vor Peer-Sweep den vorigen echten Chassis-Koerper und vor
  anschliessender Fleet-Bewegung den tatsaechlichen Post-Peer-Koerper als
  kontinuierlichen physischen Sweep-Blocker pruefen. Das ist eine
  sequenzielle einzige Autoritaet, keine zweite Bewegungssimulation.
- Host kann sich bei einem ausserhalb der bewiesenen V17-Nahszene stehenden
  Peer weiterhin selbst bewegen; der Peer bleibt gehalten. Kein V16-Far-
  Tree-Only-Fallback fuer kombinierten V17. Guest-Hull/Pack-/Robot-Dynamic-
  Source, gegenseitige native Kollisionsanbindung und echte native
  Registrierung/Abnahme bleiben notwendige Anschluss-Gates. Engineering-
  Rang und V6-Wire-Grenzen werden nicht gelockert; kein fake rank/Driver.
