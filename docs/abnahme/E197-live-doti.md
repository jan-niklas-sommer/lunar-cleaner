# E197 · Live-Balancing im echten isolierten Entwicklungsprofil

**Lieferung**: src/dev/live_balance.rs und src/ui/live_balance.rs, nur E197.
Ausgangspunkt zentraler Integrationsstand 2949dc2, E159/E160 als lokale
Voraussetzung 445f444. Keine Änderung an der regulären balancing.toml,
anderen Spielständen, Ledger, Netzwerk, Renderern oder vorhandenen
E115-/E161-Autoritätsquellen. Native E197-Route nutzt exakt den von E161
entwickelten gemeinsamen Regelpfad; kein eigener Runtime-Balance-Setter.

## Freigabe und tatsächliche Spielwirkung

- Debug-Build mit Cargo-Feature dev-tools (auch durch dev aktiviert), explizit EISPLANET_DEV_LIVE_BALANCE=1,
  E234-markierte und vom Prozess tatsächlich geleaste Sandbox. Kontext im ECS
  muss denselben tatsächlichen Root und Profilpfad der Prozesslease besitzen.
  Aktive echte Volumenwelt und bestätigter Sandbox-ModeRecord mit
  dauerhafter Erfolgssperre erforderlich. Kein Normal-/Review-/Demo- oder
  bloß selbst gesetzter ECS-Kontext, keine Kampagne oder Freigabe unbekannter
  Herkunft. E115-Altfixture ohne E156-ModeRecord bleibt bewusst gesperrt:
  zunächst eine echte explizite Sandbox über vorhandene E156-Route erstellen.
  Kein Anlegen neuer Profile oder Zwangsmigration bestehender Spiele.
- Solo oder authentifizierter Host/HOST im tatsächlichen aktiven Spiel,
  passende Netzrolle/Netzstatus, keine offenen NetRequests. Gast mit
  bestätigtem installiertem Host-ModeRecord sieht dieselben realen
  Regelwerte schreibgeschützt. Beide Dev-Clients mit explizitem Schalter
  starten; reguläre Release-Clients erhalten keine Dev-UI.
- Bewusst enge Teilmenge des bestehenden E159 future_candidate und aus
  der E157-Metadatenliste gelesene reale Einheiten und gültige Bereiche:
  Gehtempo, Sprint, Bodenbeschleunigung, Bodenbremsung, Luftbeschleunigung,
  Interaktionsreichweite, zukünftiger Feldbonus und zukünftiger Bonusanstieg.
  Diese Werte konsumieren bestehende Bewegung/Interaktion/E101 direkt aus
  Balancing. Unbegrenztes Geld, Startkonto, vergangene Preise/Buchungen,
  Forschung, Generator, Radius/Seed, Material-/Hit-Raten, Geometrie, eingefrorene
  Kampagnen- und Expeditionsdaten sind keine E197-Live-Optionen. Kein
  Inf/NaN, keine Änderung an bestehenden Konten/Feldabschlüssen. Preis-
  und Freischaltungsmodelle bleiben in den allgemeineren E159/E161-
  Profilen, nicht als fiktive E197-Regler dupliziert.

## Transaktion und bestehende Autorität

- LiveBalance::bind nur mit revisionsgesichertem realem E161-Head, Scope
  aus Welt-ID und lokalem SnapshotEpoch. stage konstruiert getrennten
  FreeplayDraft aus tatsächlich eingefrorennem Profil einschließlich
  optionaler tatsächlicher ExpeditionSettings. E159 prepare_checked und
  E157 edit_batch validieren die vollständige Kombination; jede nicht
  endliche/out-of-range Zahl, unerlaubte/fehlende Katalogzeile und jedes
  abweichende eingefrorene Profil werden atomar verworfen. Exakt vorher→nachher
  mit Einheiten, keine Mutation der aktiven Werte beim Prüfen. Fehler einer
  neuen Vorschau entzieht vorherigem Bestätigungstoken die Berechtigung.
- confirm revalidiert Hash/ModeRecord, Welt-ID, Epoch, exakte vorherige
  Regeln, Reviewrevision und aktuell geplanten Tick; danach sendet die
  native UI ausschließlich an crate::session::rules::queue_confirmed.
  E161 ist der einzige Schreiber, prüft Hostberechtigung und bestätigt
  Revisionsnummer/effective_tick. Anwendung an seinem zentralen
  vor-Movement-FixedUpdate-Hook. In Solo-Pause bleibt bestätigte Änderung
  sichtbar wartend, erst nach Fortsetzung läuft dieser echte Tick.
- observe_committed akzeptiert nur den tatsächlichen durch E161 publizierten
  neuen Head und exakt installierten neuen Profilwert mit unveränderter
  Herkunft/Welt-ID/Abstammung/monotoner Sperre. Nur dann Journal-Eintrag,
  keine UI-generierte Buchung oder Erfolgsbehauptung. Fehler, Wechsel
  von Welt/Epoch, falsche Revision oder fehlende Quittung entziehen lokale
  ausstehende Bestätigung; schließen des Menüs verwirft ungeprüfte Vorschau,
  hebt aber keine bereits vom Host bestätigte geplante E161-Aktion auf.
- Rollback ist eine neue, explizit vorgeschaut und bestätigte Hostrevision
  mit den tatsächlichen früheren Werten der jüngsten E197-Revision,
  ausschließlich wenn aktive Werte und autoritative Revision noch passen.
  Keine Wiederherstellung des alten Ledgers oder der alten Welt. Bounded
  lokales Journal maximal 64 bestätigte Revisionen und acht Werte je
  Änderung, sechs jüngste in UI; echte E197_RULE_REVISION Logs nur aus
  beobachteten Bestätigungen, ohne Spieler-/Konten-/Save-/Netzadressen.
  Rejoin-/Snapshot-epoch-Wechsel entzieht alte lokale Vorschauen,
  Rollback-History ist lokale Sitzungshilfe, keine separate Save-Autorität.
- Lokaler Export nutzt bestehenden strikten E160 Parameter-only-Schreiber.
  Vor Dateianlage erneuter vollständiger E160 Export/Import und Vergleich
  der effektiven Werte/Seed/Volumen/Kampagne/Expedition. Historisches
  inkompatibles Locked-Schema klar abweisen. Fester neuer Name
  e197-revision-{revision}-tick-{tick}.toml direkt im geleasten Profil,
  kein Überschreiben, keine Accounts/Permissions/Ledger/Saves/Netzinfos.
  Kein automatischer Versand oder Schreiben in die reguläre TOML.

## Native UI und zentraler Anschluss

ui::live_balance::install(app) aus bestehendem debug+dev-tools-Einstieg in
dev::install aufrufen. Module im bestehenden cfg-Kontext registrieren:
dev.rs pub(crate) mod live_balance; ui.rs
#[cfg(any(test, all(debug_assertions, feature = "dev-tools")))] pub mod live_balance;.
Die install-Funktion verwendet exakt session::rules::revision_head und
queue_confirmed; die separate install_with-Funktion erlaubt ausschließlich
den vertrauenswürdigen zentralen Adapter, keinen öffentlichen Wirebefehl.
Native Menüroute nur wenn ui::live_balance::available(world) wahr ist;
mount(parent) in die vorhandene exklusive ShellPanel-/Lunex-TabGroup
einsetzen, Back über vorhandenen Menübesitzer; keine zusätzliche Kamera,
kein neues GameState, keine synthetische Eingabe. Original Cozy-Papier-/Ink-/
Mint-/Apricot-Farben, vorhandene Typography, reale native Button/Activate/
TextInput und logische WidgetKeys, +/- für Controller, Dezimalpunkt/-komma
und exakte Zahlen, invalides Feld sichtbar, Vorschau/Queue getrennt, Fokus
von bestehender nativer Menüroute. Aktueller Host-Head (Revision/Tick/
Profilchecksum), tatsächliche Werte und bestätigtes Protokoll; Gast ohne
Edit-Controls. Bei bestehendem Controller keine zusätzliche Input-Map,
bereits vorhandene E121-TabNavigation nutzt native Activate-Events.
Konkrete Menüroute und native lokale Sichtabnahme besitzt Hauptagent.

session::rules::apply_confirmed ist ausschließlich der bereits vorgesehene
E161-Systemeigentümer und zentral registriert. Regelrevisionen müssen in
tatsächlichem Host-/Guest-Snapshot/Delta sichtbar und persistiert sein;
diese E197-UI konsumiert sie nur. Kein zweiter Replication-Registry-Eintrag,
keine lokal vom Gast angewandten Änderungen.

## Echte neue CPU-Regressionen

- e197_actual_sandbox_preview_atomic_stale_and_readonly_guest: tatsächlicher
  E234-Fixture-Context, generierte 100-m-VolumeRound, E156-ModeRecord,
  echte Balancing-/Ledger-/WorldProfile-Bytes, unmarkierter Prozess und Gast
  abgewiesen, staler Token/Epoch, NaN, tatsächliche Preview-/Pending-
  Trennung; nie fälschliche Erfolgsquittung vor Authority.
- e197_real_e161_ticked_apply_and_rollback_preserve_existing_world:
  echte E161 queue_confirmed/apply_confirmed, reale VolumeRound::process-
  Tickfortschreibung, zwei gemeinsame Revisionen, Walk-/Bonuswerte ändern
  und wiederherstellen, tatsächliche eingefrorene Welt, Ledger und
  unverlierbare ModeRecord-Sperre/ID bleiben gleich.
- e197_marked_actual_profile_draft_export_exact_no_overwrite: echte
  isolierte Parameterdatei im E234-Testroot mit E160 Roundtrip,
  Originalprofilbytes und unveränderte Datei beim zweiten Export.
- e197_native_field_and_preview_use_actual_activate_without_guest_write:
  echte Bevy-Aktivierungsereignisse, nativer Zahleneingabe-/Pluspfad,
  gültiges Komma/Punkt, ungültige Zahlen, Gast erhält keine Edit-Intents.

Kein paralleler Cargo-/GPU-Lauf durch diesen Agenten. Die Tests müssen im
kombinierten echten E159/E160/E161/E197-Spielbuild ausgeführt werden.
Pflichtgates: zentrale Modul-/Menüregistrierung und E161-Transport/
Revisionseigentümer, tatsächliche lokale native Dev-Menü-/Controller-/
DE+EN-Prüfung, echtes Host/Gast same-tick Anwenden/Rollback/Rejoin mit
ursprünglich unterschiedlichen lokalen TOMLs; isolierter Datei-Export
und unveränderte reguläre TOML sowie keine offiziellen Erfolge. Ticket
nicht als abgeschlossen oder abnahmebereit ausgeben, bis tatsächliche
Implementations- und lokale Pflichtbelege vorliegen.
