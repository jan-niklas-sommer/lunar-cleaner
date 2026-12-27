# E161 – ein Host-Regelpfad, Revision und Erfolgssperre

Eigenständige Lieferung auf dem Arbeitsstand `2949dc2` + E159-Quelle `445f444`.
E199/E163-Quellen enthalten die getrennte vorhandene `ExpeditionSettings`-Resource;
ihre Integration ist beim Hauptagenten. Der getrennte 09b4f57-Cherry-Pick hätte hier
`src/save.rs` berührt und wurde ohne fremde Arbeit abgebrochen. Nur die drei
abgesprochenen Modus-/Regeldateien werden ausgeliefert.

## Vertrag und Grenzen

- Eine `ModeRecord`-Welt-ID, unveränderliche Herkunft/Abstammung, Profilformat,
  Seed, Volume-/Generator- und Campaign-Digest bleiben unverändert. Nur bereits
  erfolgsgesperrte Freeplay-/Sandbox-Welten dürfen eine neue aktive Regelrevision
  erhalten. `CustomRules` ist zusätzlich dauerhaft gesetzt. Rücknahme ist neue
  monoton steigende Revision, nie eine Wiederherstellung alter Konten oder Erfolge.
- Das bisherige WM01-Format und die V4/CP02-Abschnitts-ID bleiben für Revision 0
  exakt unverändert; ab tatsächlicher Änderung folgt der strikt begrenzte RV01-
  Kopf mit Nummer, wirksamem Tick und Vorgänger-Digest. Unbekannte/überzählige
  Bytes, fehlende Locks, vergangene/zu frühe Revision, andere Welt, Ableger oder
  unveränderte Bestätigung werden abgelehnt. Vollständiger aktueller Balancing-
  Inhalt wird wie zuvor gegen die Modusidentität geprüft. Die Revision ist kein
  kryptographischer Nachweis eines legitimen Spiels aus einer manipulierten EXE.
- E159 echte typisierte Allowlist wird wiederverwendet. Höchstens 128 geänderte
  Schlüssel, keine neuen Parameter. Erlös-/Bonusregeln nur ab bestätigtem Tick;
  Startgeld, Geometrie, Generator, Materialtarife, Klima, Kampagne, Expedition und
  bestehende Abschluss-/Kaufbelege bleiben unverändert. Die echte E101-
  Kontoprüfung nutzt Startgeld und bereits gebuchte kumulative Quittungen;
  deshalb sind zukünftige Bonusparameter ohne neue Buchung möglich. Keine
  Unendlich-Währung, Alle-Forschung-Entsperrung oder fiktive Wetter-/Komfortregler.
- `session::rules::queue_confirmed(world,&HostRuleProposal)` konsumiert exakt
  erneut bestätigte E159-Basis, WorldId, lokale SnapshotEpoch, aktuelle Hostrolle,
  lokales HOST-PlayerId und nächsten Simulations-Tick. Rekonstruiert den Zielwert
  aus dem aktuellen gültigen Profil; ein abweichender Target-Draft ist ungültig.
  E197 verwendet dieselbe Transaktion für Änderungen und Rücknahme. Maximal ein
  Pending; `cancel_queued` nur exakt passender Preview-Token, vor Wirksamwerden.
  Die separate vorhandene ExpeditionSettings-Resource wird nie ersetzt. E159s
  historisches `target.expedition()==None` bedeutet nicht Entfernen bestehender
  Regeln; explizite Expedition im E197-Ziel muss exakt übereinstimmen.
- `apply_confirmed` publiziert allein Balancing und ModeRecord exklusiv. Weder
  Ledger, Spieler, Forschungsstand, Natur/Discovery, Feldabschluss noch
  Spielstanddatei werden darin angefasst. Aktiver Profilkopf ist `revision_head`,
  Fehler optional `LastRuleFailure`. Pending darf nie in neue Welt mitwandern.
- Authentifizierter bestehender Depth-Transport erhält nur nach Revision >0
  `__world_rule_revision_v1`, begrenzt auf 128 KiB. Der kleine Kopf bleibt in
  Folgedeltas; vollständiges Balancing + ModeRecord nur bei geänderter Version.
  Gast bereitet getrennt vor, vergleicht alte und neue kanonische Werte durch
  erneutes E159-Edit derselben tatsächlich eingefrorenen Welt. Keine Registry-
  Schattenkopie, kein Gast-Action, keine eigene Verbindung oder Zeitquelle.
  Installiert die zwei Ressourcen erst mit erfolgreich akzeptiertem echtem
  Delta. Ältere Revision, falsche Welt, fehlender Kopf, doppelter/unbekannter
  Tag, unbestätigter früher Tick und geänderte verbotene Felder scheitern.
  Mehrere verpasste Revisionen können nachweisbar zu denselben Werten führen.

## Zentraler Anschluss (Hauptagent)

1. `src/session.rs`: `pub mod rules;` und in existierende `SessionPlugin`
   `FixedUpdate` **nach SimSet::Input vor SimSet::Movement**:
   `rules::apply_confirmed.after(SimSet::Input).before(SimSet::Movement)` mit
   denselben `run_if(simulation_advances)` und `run_if(in_state(GameState::Playing))`.
   In tatsächlichem `begin_session...`/neuer Runde `rules::clear_pending(world)`.
   Keine zweite Tick-Uhr. Der existierende Thaw erhöht VolumeRound.tick genau
   einmal; Snapshot-/Delta-Ausgabe darf die Änderung erst danach absenden.
2. Gast darf keine Regel-Requests an Host senden. Der E159 native aktive
   Freeplay-Editor verbindet bestätigten `FutureRulePlan::confirm` mit
   `queue_confirmed`; E197 verwendet exakt dieselbe API. `RevisionPreview`
   liefert WorldId/Revision/Wirkungstick und alte/neue kanonische Prüfsumme.
3. `src/net.rs`: `pub(crate) mod mode_sync;`. `HostDepth` hält ein optionales
   `RuleRevisionHead` als zuletzt erfolgreich vorbereiteten Transfer-Stand.
   `start_snapshot`: bestehendes `mode::append_active` kodiert vollständigen
   aktuellen Kopf automatisch. Setze last_sent erst nach erfolgreicher Offer-
   Erstellung auf `rules::revision_head(world)`. `start_delta`: vor
   `DeltaMeta`-Erstellung `mode_sync::append_delta(world,&mut states,last_sent)?`;
   Ergebnis erst nach erfolgreicher Pending-/Offer-Erstellung übernehmen.
   HostDepth::reset leert den kleinen Senderstand. Kein zweiter Netzwerkpfad.
4. `apply_delta`: **vor** `Replication::prepare_changes` und allen fachlichen
   Prüfungen `let rule_change=mode_sync::prepare_delta(world,&mut meta.states,
   meta.simulation_tick)?;`. Relevante Validatoren erhalten `rule_change.as_ref()
   .map_or_else(||world.resource::<Balancing>(), |p|p.values())`. Der bestehende
   E199/E163/E101-Checkpoint mitsamt Rollback und Forschungsprüfung bleibt.
   Falls `validate_core_changes` bislang alte Balancing liest, neue explizite
   Values-Variante nutzen, normalen Legacy-Aufrufer unverändert belassen.
   Erst **nach** dem letzten erfolgreichen falliblen Schritt und der gleichen
   atomaren Registry-/Volumeninstallation `mode_sync::install_delta(world,
   rule_change)`. Nach erfolgreich angenommenem Delta `GuestDepth.verified_mode`
   auf den tatsächlichen nun installierten ModeRecord aktualisieren (auch None).
5. Detachtes Save-/Snapshot-Prepare: nach echtem VolumeSave-Tick und validiertem
   ModeRecord `mode.validate_revision_tick(saved.simulation_tick)?` (im
   `src/save.rs` und `src/net/depth_sync.rs`). Same-transport full snapshot:
   bestehenden `before.restore_rejoin` durch `mode_sync::validate_rejoin(world,
   before,after,&prepared.values,&prepared.volume.profile,
   prepared.campaign.as_ref(),prepared.volume.simulation_tick)?` ersetzen;
   alte None-/Some-Formregel und E199-Expeditionsidentitätsprüfung bleiben.
   `install_volume_snapshot` same-round statt exaktem Mode-/Balancing-Vergleich
   `mode_sync::same_round_rules(...)`; übrige Role/Seed/Volume/Campaign-Gates
   unverändert. Im same-Branch tatsächliche eingehende `values.clone()` einsetzen,
   damit bestätigte Revision ohne unnötiges RoundSetup übernommen wird.
   Neue unabhängige Welt/Verbindung bekommt ausschließlich den vollständigen
   neuen validierten Hostprofilkopf. `SnapshotEpoch` bleibt lokaler Schutz.
6. Bereitstellung `JoinRuleReview::from_verified(&local_comparison,&host_values,
   mode.as_ref())`: aus bereits geprüftem, noch nicht installiertem Gastangebot
   Modus, Formatversion, Revision, Tick, Sperrgründe und kompletter typisierter
   Balancing-Diff (TOML nur als Anzeige, kein erneutes Lesen, keine lokale
   Gültigkeitsquelle). Nur UI consuming/pending offer gate zeigt das wirklich
   vor Welteintritt: diese native Beitrittsanzeige/Bestätigung muss der
   zentrale Netzwerk-/Menüanschluss hinzufügen, vorhandene Timeout/Credit-
   Regeln beachten; keine bloße DTO-Vorschau als fertiger UI-Nachweis ausgeben.
   Für initiales Gastprofil ist das echte validierte Hostangebot Autorität,
   lokale TOML nur Vergleich. Keine Erfolge aus lokaler Kampagne übernehmen.

## Reale CPU-Regressionspfade (noch zentral auszuführen)

`cargo test e161_ -- --nocapture`: echte Seed42 Freeplay-Runde aus dem
E157-Editor, tatsächliche `VolumeRound::process` mit bestehendem Wärme-Treffer,
Hostprüfung, gleiche Tickrevision und empfangenes Adapterprofil, alte Feld-/
Kontodaten bitgleich, Monotonie und übersprungener Edit+Rollback; doppelte und
verfälschte Tagdaten, zu früher Tick, Gastversuch, alter WorldId/Mode, abweichender
Seed42 Kampagnenmodus, falsches Cancel und veraltete lokale Epoch werden geprüft.
Die Gast-Runde hat im Adapter-Test das bereits validierte Baseline-Mode-Blob;
keine behauptete echte Transport-/Datei-Abnahme. `e159_`, `e156_`, E101, E112,
E199/E163 und E197 müssen im verbundenen Stand grün bleiben. Eigene Prüfung
hier nur Rustformat/Quellvertrag; keine parallele Cargo/GPU, kein eigener
Native- oder Zwei-Rechner-Lauf. Echter Host/Gast-Verbindungsnachweis mit
abweichender lokaler TOML, Live-Regelfenster, tatsächlicher persistierter
Save-Roundtrip und Rejoin nach Profilwechsel bleiben fachliche Rest-Gates.

## Produktive Integration – R23

In getrenntem Worktree auf `07fed15` + E161-Quellen: Schritte 1–5 sind jetzt
angebunden, nicht mehr nur Vorschlag. `HostDepth` erkennt reine Regeländerung
auch bei idle ohne geänderte Registry; E199/163 nutzt für seinen bestehenden
reversiblen Sparse-Checkpoint die einmal geprüften künftigen Werte. Gastdeltas
ersetzen den Modus erst zusammen mit allen bestehenden atomaren Feld-/Ledger-
Prüfungen. V4- und CP02-Nachfolger vergleichen das bisherige tatsächlich
validierte Balancing und erlauben nur die sichere Aggregate-Allowlist. Der
CP02-Vergleich seiner *VolumeProfile*-Bytes bleibt exakt bestehen. Nativer
E159-Bestätigungsbutton führt über dieselbe Queue; pausiertes Solo zeigt den
bestätigten künftigen Tick und übernimmt erst bei wirklichem Weiterlaufen.
Die kleine echte E161-Seed42-Testwelt hat ausdrücklich kein Expeditionprofil
(die großen offiziellen Fundstellen passen nicht auf 100 m Radius). Standard-
Kampagne bleibt unverändert. Struktur-Metadatenprüfung der drei E161-Module
mit gepinnten Bevy/Serde/TOML/Postcard-Bibliotheken und eng begrenzten
Kompatibilitätsfixtures erfolgreich; keine Aussage über den vollständigen
R23-Build, native Abnahme oder tatsächlich verbundenen zweiten Rechner.

## Bewusster interaktiver Beitritt (zweite Integration)

Native `SessionMenuPlugin` initialisiert den UI-Fähigkeitsmarker. Bei einem
normalen neuen expliziten Hostangebot in `GameState::Menu` wartet GuestDepth
nach bereits erfolgreicher Authentifizierung, Protokoll-/Checksum-/voller
semantischer Worker-Prüfung mit genau *einer* detached Snapshot-Instanz auf
bewusste lokale Bestätigung. Keine World-Installation und kein Complete-
Credit bis der Button mit exakt der aktuellen Worker-Seriennummer bestätigt
ist. Alter Snapshot/Token, neue Verbindung, Abbruch, neuer Epoch oder
vorhandenes 600s-Staging-Limit darf nichts installieren. Normale alte
ungetaggte Volumenwelten und bewusst headless CPU-Verbindungsprüfungen
bleiben im historischen Pfad. Wiederverbindung innerhalb derselben laufenden
Gastsitzung behält den letzten bestätigten Modus und tatsächliches
Expeditionsprofil über den Transportwechsel; alte/fremde Identität kann nicht
heimlich ersetzt werden. Neue bewusst gewählte Menüverbindung beginnt mit
neuem Hostangebot.

Die echte bestehende Menüseite *Einladung* zeigt Hostmodus/Seed, Radius,
Generator, Profilformat, Revision, Wirkungstick, erlaubte/gesperrte Erfolge
und Gründe. Alle Unterschiede zur tatsächlichen lokalen TOML werden in
Seiten von sechs Zeilen angezeigt (Balancing, Eisschichten, Kampagne,
Expedition). Die lokale Datei dient ausschließlich zum sichtbaren Vergleich;
falls ungültig, wird dieser Umstand offengelegt, ohne gültige Hostregeln zu
verwerfen. Die vorhandenen Tastatur-/Controller-/Maus-Aktionen und Abbrechen-
Taste bleiben. Eine neue ausdrückliche Bestätigung bedeutet nur Übernahme
des geprüften Hostangebots, keine Kontoautorisierung oder Upload.

Weitere tatsächliche CPU-Tests im zentralen Ziel: `e161_interactive_join...`
validiert den echten asynchronen Snapshotworker, hält alten Worldzustand bis
korrektem Token, verwirft altes akzeptiertes Angebot beim neuen authentischen
Transfer und vergleicht tatsächliche Ledgerbytes nach Einbau. Der bestehende
E199/E163-reale Volumen-/Discovery-Test bekommt zusätzlich eine E161-Revision
im selben Tick und prüft, dass ein fehlerhafter Expeditionsabschnitt keine
Regeln, Ledgerdaten oder Felder teilweise übernimmt. `e161_real_v4_and_cp02...`
nutzt zwei isolierte Sandbox-Fixtures, echte Speichern-/Laden-Pfade und
verifiziert, dass die alte Revision nicht einmal in denselben Welt-Slot
zurückschreiben kann. Keine vorgetäuschte GPU/Native-UI-Abnahme. In aktualisierten
nativen Testpfaden mit explizitem Modus ist die zusätzliche echte
Gastbestätigung zu bedienen; die üblichen Legacy-Testpfade sind unverändert.
