# E263 - Host beobachtet tatsaechliche akzeptierte Gast-Werkzeuge

**Stand:** ausschliesslich Quelle / statische Diff-Pruefung. Kein Build,
keine CPU-/GPU-/Netzwerk-Ausfuehrung und keine neue native Bild-/Tonabnahme.
Dies ist der vorhandene kanonische Beobachtungsanschluss, noch nicht der
fertige Remote-Renderer fuer 14 Werkzeuge.

## Direkte 10 Werkzeuge, keine neue Autoritaet

`HostEvent::Heat(action)` kann jetzt `action.remote_accepted_direct()` liefern:
`RemoteAcceptedDirect { binding, decision: EquipmentActionDecision }`. Die
einzige Quelle ist die schon existierende V9/V10-`incoming_equipment`-Aktion,
nach realem kanonischem Delta, Auszahlung/Observer und Objektmarkierung, ohne
Sendefehler. Nur exakt aktueller authentifizierter Gast, tatsaechliche
unterstuetzte Katalog-ID, aktuelles Equipment (Index 0..9, Generation), echter
akzeptierter Outcome, identischer Command- und Source-Stand, passende
Ground-/Object-/NoContact-Quittung. Denied/ShopPending/Stale/ACK/Rejoin werden
niemals zu einem gesehenen Werkzeug. NoContact behaelt keine Kontaktwirkung.
Diese lokale Ansicht ist unabhaengig von der optionalen optischen Antwortqueue;
sie versendet kein zusaetzliches Paket, fuehrt keine Heat-/Cash-Aktion aus,
verliert keine Receipt-Reihenfolge und erhaelt keine zweite Cadence.

Das bisherige V8/V9/V10-`remote_accepted_breath()` fuer Hauch und V11-Wire bleiben
unveraendert. Index 0 ist auch im neuen typisierten Direktread enthalten; der
vorhandene Hauch-Renderer hat hier exklusiv Vorrang, kein zweiter Strich oder
Sound. Die 1..9 Remote-Prop-/FX-Verbraucher folgen getrennt.

## Vier konfigurierte spaete Werkzeuge

`SessionTick.configured_visual.guest_events` (maximal die bestehende Queue-
Visualkapazitaet 256) ist exakt der bestehende `GuestConfiguredVisual`-Nachweis:
`Vec<(SessionBinding, ConfiguredLifecycle)>`, Original Equip-Generation,
Accepted Command/Source, Mount-Generation und Serial sowie bestehende
ActivationOnly/Started/Ground/Object/NoContact/Cancelled-Phasen. Die Quellen
sind keine eingehenden oder wiedergegebenen Pakete. Derselbe echte
`HostConfiguredEffects::guest_lifecycles`-Aufruf erzeugt sie bereits aus
Akzeptanz, Queue und tatsaechlicher Due-Quittung; die existierende V10-
Antwort wird genau wie zuvor einmal versendet. Der Host erhaelt danach nur
noch aktuelle lokale Beobachtungen: dieselbe World, aktiver authentifizierter
Gast und dasselbe aktuelle konfigurierte Equipment, akzeptierte Source-
Frontier, bestaetigte Owner-Zeit, real passende aktuelle Objektmarkrevision.
Ein verdraengtes optisches Paket wird nicht als Replay aufgebaut. Keine
zusaetzliche Warteschlange, kein Timer, kein Transfer oder Hit-Reg-Mechanismus.
Solo/Gast-Batches enthalten keine solchen Host-Beobachtungen.

## Noch notwendiger nativer Anschluss

- Original sichtbar geladener Remote-Avatar und dessen aktuelle publizierte
  originale Hand-/Arm-Hierarchie samt Originalwerkzeug-Prop/Grip/Effect-
  Markern. Bestehende Originaldateien und Asset-Handles wiederverwenden, nie
  einen zweiten Satz lokaler Handschuhe oder eine Kamera als erfundenen
  Remote-Auslass. Keine Remote-Aktivierung bei fehlender Szene, Swim, Rejoin,
  unaktueller Ausruestung oder nicht belegtem Pose-/Mount-Read. Current Session,
  World, Eq-Generation, Source und aktuelle kanonische Kontakt-/Objekteinfassung
  muessen beim Paint nochmals zusammenpassen; andernfalls Ausblenden.
- E263 bisheriger einziger `SharedToolEffects`-Pool (12 Slots) samt aktuellem
  Late-Draw, Original-PCM-Cues und eine streng begrenzte Remote-Stimme. Nur
  echte akzeptierte Identitaeten, keine gehaltene Eingabe/Retry, kein
  hypothetischer Kontakt oder Nachspielen unsichtbarer Ereignisse. Eine
  spaete konfigurierte Phase ohne passenden sichtbaren Started-Nachweis
  darf keinen Remote-Effekt erfinden. Hauch bleibt separat/exklusiv.
- Umgekehrte Beobachtung Guest sieht Host ausserhalb Hauch erfordert explizit
  separat ausgehandelten authentifizierten Beobachtungsverkehr; V11 bleibt
  Hauch-only, V12 Compact-Transport unveraendert. Kein Aus-dem-Delta-Raten.
- Source-Regressionsfixture `remote_direct_observation_requires_same_actual_accepted_tuple`
  prueft die zehn direkten Indizes in beiden bestehenden Equipment-Modi mit
  synthetischer Bestandsquittung; falscher Source/Session, Sendefehler, Denial,
  nicht-direkte Stufe und erfundene NoContact-Auszahlung werden abgelehnt.
  Noch nicht ausgefuehrt und kein nativer oder echter Gameplay-Nachweis.
  Gemeinsamer E250-Check: echte all14 Host/Gast-Bilder, Source-/Mount-Wechsel,
  Queue-Stress, Rejoin, Objektwechsel, NoContact-Audio, Sichtbarkeits-/LOD- und
  Performance-Probe. Keine lokale Mehrfachpruefung vorweggenommen.
