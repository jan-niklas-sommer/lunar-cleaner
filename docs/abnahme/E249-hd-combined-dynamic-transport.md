# E249 V17/V18 – tatsaechlicher authentifizierter Dynamiktransport (T1)

Quellstand, keine lokalen Builds, Tests oder GPU-Pruefungen.

- V18 hat eigene feste Role-/Size-/Tag-Grenzen, eingehende Decoder
  verlangen die authentifizierte SessionBinding, alter V1–V17 Decoder
  interpretiert die neuen Frames nicht um. Die optionale tatsaechliche
  Host-Dynamikbeobachtung liegt in eigenem Kapazitaet-1-Slot pro
  Richtung, nicht in der vorhandenen zuverlaessigen Paid-/Frost-/V6-/
  V14-Warteschlange. ACK/Revoke bleiben im zuverlaessigen bestehenden
  Kanal. Nur die tatsaechlich ausgewaehlte V17-Topologie verwendet V18.
- Realer Owner `publish_hd_combined_dynamic`: exakte aktuelle
  abgeschlossene Source/V5-Clock, tatsaechliche aktuelle Challenge,
  identischer bezahlter statischer Roster und actual NativeDynamicWitness.
  Jeder Robot-ID/Kind/Ground/Activity/confirmed_m2 wird mit der echten
  kanonischen Industry-Read verglichen. Native Heading/Track-Witness ist
  weiterhin zwingend; Pack-Reserve/Thrust/Ignition stammen aus demselben
  echten bezahlten Owner, keine zweite Reserve. Nur echte erfolgreich
  eingereihte aktuelle Frames werden in begrenzter Folge (32) gehalten.
- `GuestHdCombinedDynamicRead::new/sync/candidate/initial_candidate`
  liefert ausschliesslich aktuellen bereits angewandten Frost-Source und
  vollstaendige gleiche V5-Clock auf genau dieser authentifizierten
  V17-Challenge/Binding. Keine veraltete initiale Geometrie, kein
  erfundener Robot. Exakte Paid-ID/Kind-Closure und frozen Area-/Pack-
  Grenzen; bei gleicher statischer Capture-Frame zusaetzlich Bitvergleich
  zum tatsaechlichen FRINDVW1. Native `confirm_native_current`/`acknowledge`
  erfordert den echten Original-Dynamic-Witness. Nur der konkrete
  aktuelle Frame wird als tatsaechliche Native-Readiness gestempelt.
- Der initiale echte V18-ACK kann einen exakt gesendeten aktuellen
  Frontier aus der begrenzten Historie bestaetigen, ohne die Host-Uhr
  einzufrieren. Maximal ein Retry pro 250ms bis Grant; keine Live-ACK-Flut.
  Ein Host-Grant benoetigt tatsaechlichen V17-ACK, tatsaechlichen V18-ACK,
  aktuellen gesendeten V18-Source und die vorhandene aktuelle Station-/
  Industry-Native-Closure. Kein altes V15/V17-Frame allein reicht. Guest
  Grant + aktuell installierte native Dynamik sind gemeinsam noetig;
  Source-/Clock-Skew haelt den Guest, keine Geometrie wird vorgetaeuscht
  und ein stabiler Grant wird nicht allein wegen Skew widerrufen.
  Nach jedem Poll wird der aktuelle native Dynamik-Frontier neu geprueft,
  bis dahin nur bestaetigte Read-Events, keine Prediction/Heat.
- Disconnect/Recover/Revoke entfernen aktive Dynamic-/Static-Frontier;
  retired monotone Folge ist nur Anti-Replay, keine sichtbare Freigabe.
  Der alte V17-null-Robot-Gate bleibt in T1 bewusst bestehen; die echte
  native Dynamic-Robot-/Pack-/Fleet-Proof-Aktivierung und aktuelle
  zentrale Installation folgen in einem getrennten Paket. Kein Rank-/
  Far-Scope, keine Fake-Grant-Aussage.
- V17-Station: aktueller aktiver/geschlossener Host-Read erlaubt echten
  Paid-Stage-Readback; nur tatsaechlich veroeffentlichte gepruefte
  `PreparedStationPublication` im aktuellen aktiven Frame und ohne
  authentifizierten Peer kann die vorhandene eine Ledger-Debitroute
  ueberhaupt nutzen (alle Rank-/Purchase-Gates bleiben). Tatsaechlich
  bezahlter Wing setzt eine native Support-Rebind-Barriere, kein Ticket/
  naechster Host-Motion-Tick bis `refresh_hd_combined_station_support`
  dieselbe sichtbar propagierte Original-Closure am aktuellen
  geschlossenen Frame in denselben bestehenden Peer-Support spiegelt.
  Connected-Purchase bleibt strikt gesperrt.


## T2 â€“ echte dynamische native Freigabe und lokale Roboter-Autoritaet

- Kein pauschales `robots.is_empty()` ersetzt mehr den physischen
  Nachweis. Nur exakt ausgewaehlter V17 Host mit konkretem NativeSceneRead
  und zusaetzlichen `matches_host_pending_dynamic`,
  `matches_host_request_dynamic`, `matches_guest_dynamic` darf auch reale
  vorhandene bezahlte Robot-Zeilen verarbeiten. Alle Defaults verweigern.
  Host vor erstem Ticket echte lokale originale Robot-/Pack-/Fleet-Quelle;
  nach ACK exakter aktueller tatsaechlich gesendeter V18-Full-Clock-/Source-
  Frame und aktueller originaler nativer Dynamic-Proof. Guest aktueller
  angewandter Frame, echte native dynamische Geometrie, beide ACKs und
  authentifizierter Grant. Kein statischer Hash oder Empty-Fallback.
- `NativeIndustryScene::combined_host_robot_source` muss konkrete aktuelle
  ausgewahlte originale Track-/RobotScene am echten Host bestaetigen.
  Quote/Kauf nur ohne authentifizierten Peer (Roster bleibt im Challenge
  unveraendert); echte aktuelle lokale Assign/Pause/Cancel und Robot-Work
  bei verbundener Gegenstelle nur nach echter lower V17/V18-Freigabe.
  Fehlender aktueller Robot-Scene-Witness liefert weder Robot-Supply noch
  WorkPermit/Traversal/Heat/Area, normaler bestehender Supply-/Industrie-
  Owner kann weiterlaufen. Keine neue Guest-Roboter- oder Rangautoritaet.
- V17 ausgewahlte Host-Save-/Restore-Robot-Zeilen sind nur mit demselben
  bereits verpflichtenden konkreten `confirmed_robot_support_profile`,
  `confirmed_robot` und `confirmed_saved_robot_topology` zugelassen.
  Andere Host-Profile bleiben abgewiesen, alte Slots/Bytes/Migration und
  Robotics-/Engineering-Rank-Gates unveraendert.
- Host wartet nicht auf dynamische ACKs durch Sperren des gesamten Socket-
  Polls. Aktueller eigener realer lokaler Scene kann seinen bestehenden
  einen Owner-Takt weiter ausfuehren; noch nicht freigegebene Peer-Inputs
  sind gesperrt. Fuer kurzfristig nicht aktuelle optische/Koerperquellen
  denselben realen V17-Modaltick mit tatsaechlich sicheren Blocker-
  Callbacks und `simulation_paused` verwenden: zero-dt Fuss bleibt stehen,
  kein Pack-Thrust, kein Peer-Held-Input/Heat. Nur tatsaechliche akzeptierte
  normale Transport-/Connection-Folge kann wie vorher eine echte
  kanonische zero-dt ConfirmedWorldFrame ausloesen. Kein zweiter Tick.
  Guest-Skew bleibt Pending/Hold, kein bloss deswegen widerrufener Grant.

Nur statische Quell-/Diff-Pruefung; keine lokalen Builds, Tests oder GPU.
