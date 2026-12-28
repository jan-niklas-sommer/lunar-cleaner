# E249 – Ein atomarer globaler Checkpoint für Frost, Wallet, Story und Host

**Codec:** `.forest-globe-checkpoint`, eigene Magic `FRGLBCP1`, Schema 1; bislang bestehende `.forest-globe`, `.forest-preview` und Volume-Slots bleiben ausdrücklich bei ihren vorhandenen Formaten und Loadern. Äußeres begrenztes Längen-/Checksum-Frame mit separaten exakt begrenzten Sections. Die Forest-Section ist **genau der vorhandene FORESTV1-Codec** (`save::encode`, `save::decode`), einschließlich des einzigen FrostSnapshot und Wallet. Ein vorhandener `StorySnapshot` (E248) trägt seine originalen Meilensteinschlüssel, nicht eine neue Bonuswirtschaft. Optional enthält die Network-Section nur `ReplicaSnapshot.version`, `WorldIdentity`, `sequence`, `PeerFrontier`-Liste. Der echte `ReplicaSnapshot` wird beim Laden aus genau diesem validierten FrostSnapshot, der bereits bezahlten Wallet-Fläche und den Metadaten rekonstruiert. Keine zweite serialisierte Maske, kein zweites Wallet, kein Sidecar, keine neue Auszahlung.

## Registrierungsschnittstelle

```rust
let context = CheckpointContext {
    profile: &global_profile,
    layout: &layout,
    story_settings: &frozen_story_settings,
    asset_root: &asset_root,
    sandbox,
};
// Nur beim Erzeugen einer neuen globalen Host-Epoche:
let profile_token = global_checkpoint_network_profile(
    context.profile, &economy, context.story_settings,
)?;
// Nutze den Token mit dem bestehenden CSPRNG-Epochen-Handshake.
// Der Token bindet eingefrorene Globus-Identität, kompletten tatsächlichen
// Werkzeugkatalog, Wirtschaft und Story-Regeln. Kein Authentifizierungsersatz.

// Nur an einem synchronen, abgeschlossenen autoritativen Tick:
let replica = host.snapshot(); // optional für echte Solo-Sitzung None
let cp = capture_global_checkpoint(
    &context, host.surface(), &economy, &story, Some(&replica),
)?;
write_global_checkpoint(&explicit_checkpoint_path, &context, &cp)?;

// Cold restart: Host(None) adoptiert explizit nur die gespeicherte Epoche.
// Warm rejoin: exakte bekannte WorldIdentity und mindestens bekannte Sequenz.
let restored = load_global_checkpoint(
    &explicit_checkpoint_path, &context,
    CheckpointExpectation::host(Some(expected_world), minimum_source_sequence),
)?;
// Alternativ Solo: CheckpointExpectation::solo().
// Bei bekanntem früherem exaktem Checkpoint inkl. Wallet/Peer-Anker:
// load_global_checkpoint_successor(path, &context, &prior_checkpoint).
```

`LoadedGlobalCheckpoint` liefert `LoadedAuthority::Solo(FrostSurface)` oder `LoadedAuthority::Host(FrostHost)` (nicht beide), vorhandene `ForestEconomy`, kanonischen `GlobalStoryAdapter`, exakte Quellsequenz und Profil-Token. Erst nach vollständiger Validierung alle gemeinsam installieren; lokale Wärme-/Eingabe-/Render-/Audio-Caches invalidieren und den bestehenden sicheren Spawn-/Rejoin-Pfad benutzen. Native Host-Anschluss kann `authority.replica_snapshot()` für vorhandenen Transport-Resume nehmen; transient im RAM, nicht als zweite gespeicherte Maske. Alte lokale Spielerpose wird nicht erfunden. Gast erhält den identischen autoritativen ReplicaSnapshot und das passende StorySnapshot ausschließlich zur lesenden Anzeige, nicht zum Wallet-Buchen.

## Fail-closed Regeln

- Exakte tatsächliche Globe-/Layoutidentität, Sandboxrolle, vollständiger statischer Economy-/Story-Profil-Token; Story-Konfiguration und Welt-ID gegen echte Layout-/Regiongenerierung geprüft. Netzwerk-Epoche bei bekannter Wiederverbindung muss exakt passen.
- Quell-Story-Sequenz und autoritative Host-Replica-Sequenz müssen bei Netzwerk übereinstimmen, einschließlich angenommener Nullflächenaktionen; kein Rücksetzen beim Wechsel Solo→Host oder neues Nummerieren beim Laden. Ein alter Solo-Stand ohne diese gemeinsame Frontier ist keine implizit migrierte Host-Sitzung.
- Netzwerk-Capture benötigt exakt dieselben Frostzellen und bitgleiche kumulierte bezahlte Fläche aus aktuellem Host/Wallet. Das neue Profil setzt absichtlich denselben Host-Spielprofil-Token bei Erzeugung voraus; keine Umdeutung fremder gespeicherter Netzwerkepochen.
- Zusätzlich zur vorhandenen Story-Restore-Prüfung wird jede tatsächliche Dorf-/Außenregion von der **einen** gespeicherten Frostmaske gegen ihren gefrorenen Ursprung rein lesend mit `RegionPartition` und einem temporären bestehenden `RegionAccumulator` validiert. Auch zwei formal gültige Checkpoints mit (numerisch) gleicher Gesamtfläche, aber Auftaufort in unterschiedlichen Dörfern, können nicht vermischt werden. Maximal eine mm²-Einheit pro Bucket Rundungsdifferenz für legitime F64-Reihenfolge; kein bezahlter Flächen- oder Schlüssel-Transfer. Kein `Progression::apply`, keine Economy-Mutation bei dieser Verifikation.
- Atomare Speicherung wie `save.rs`: geprüfte Sections/Checksum, begrenzter Lesevorgang, eindeutige `create_new`-Tempdatei im selben Verzeichnis, `write_all` und `sync_all`, neuer Slot über no-clobber Hardlink, bestehender Slot über OS-atomare Umbenennung; niemals vorher löschen. Vor Ersatz erneut exakt den vorher gelesenen Slot prüfen. Ein einzelner autorisierter Host serialisiert Schreibzugriffe; konkurrierende fremde Dateisystemschreiber außerhalb des Vertrags. Alte, fremde, symlink-/nichtreguläre oder beschädigte Pfade werden nicht überschrieben.
- Nachfolgerprüfung verweigert Rückfrieren jeder gespeicherten Zelle, rückläufige bezahlte Fläche/Ausgaben/Besitz, ältere Story-Frontier/Meilensteine, alte Peer-/Session-Frontiers und Wechsel von Netzwerkmodus/Epoche. Kauf-only Änderungen gleicher Quellsequenz dürfen die Story nicht verändern, älteres Wallet wird genauso verweigert. `minimum_source_sequence` schützt den bekannten Live-Frontier; ein externer Austausch der gesamten Datei gegen einen älteren gültigen Stand lässt sich beim kalten Neustart ohne vertrauenswürdigen zuvor bekannten Anker nicht beweisen. `load_global_checkpoint_successor` vergleicht auch gegen diesen exakten prioren Checkpoint.

## CPU-Prüfpfad

`cargo test --locked --offline --example forest_global_checkpoint_cpu global_checkpoint::tests -- --nocapture --test-threads=1` verwendet die tatsächlichen Bevy-0.20.1-Kernmodule, realen Seed 42/R2000 und `assets/balancing.toml`. Tests nutzen den inzwischen integrierten `FrostHost::apply_with_before`-Hook, die einmalig konsumierbaren AreaReceipts und die tatsächliche Wallet-Kauf-/Restore-API. Kein Simulator, kein neu erfundener Witness, keine GPU, keine produktiven Spielstandpfade.

Zielfall: echte 31 entlohnte, räumlich getrennte Atemimpulse zweier autorisierter Peerfrontiers, bezahlter erster Upgrade-Kauf, Story im realen Dorf, zusammengesetztes Checkpoint-Frame, identische Rekonstruktion des Host/Gast-/Wallet-/Story-Standes, identischer Byte-Roundtrip, echtes rejoin zum selben bereits bezahlten Cap ohne Neuauszahlung; alte und gleiche Sequenz mit älterem Wallet/Peer-Frontier, Header-/Abschnittlängen, Checksum/Corruption, fremder Profil-/Epochenwert und eigene Solo-Variante. **Tatsächlicher CPU-Nachweis: 2/2 fokussierte Tests grün (34,03 s).** Dorf-ID 353, 31 entlohnte Impulse und Wiederholungsfrontier 32 nach neuer Peer-Session; unveränderte autoritative Fläche 0,309262005 m², bezahlter Feuerstock, Restgeld 0,009262005. Exakter Checkpoint-Roundtrip: FORESTV1-Section 19.826 Bytes, StorySnapshot 901 Bytes, Netzwerk-Metadaten nur 20 Bytes (keine Frost-/Wallet-Kopie). Erneuter akzeptierter gleicher Cap 0 m², keine Auszahlung, exakter Gast-/Host-Rejoin; ältere und gleich-sequente Wallet-/Peer-Rücksetzung verweigert. Gleichflächige Fremddorf-Story, falsche Welt/Epoche/Profil/Source/Peer, kaputte Abschnitte/Checksum und Legacy-Overwrite nachweislich verweigert; Solo-Variante korrekt ohne Network-Section.

**Native Restgates:** Produktions-/Preview-Einstieg an diese API und expliziten Slot binden, Story-/Host-Aufbau auf demselben Tick, tatsächlicher Host↔Gast-Neustart und echte Spielansicht. Meilensteinbonus bleibt nicht ausgezahlt, bis der separate autoritative keyed Wallet-Hook tatsächlich implementiert ist. Kein formales E249-Abschließen durch CPU-Codec allein.

## Erweiterung E245/E281: stabile Objekt-Waermemarken, Schema 2

`capture_global_checkpoint_with_objects(context, frost, economy, story, replica,
objects)` erfasst denselben autoritativen Spielstand mit dem echten
`GlobalObjectMarks`-Snapshot. Ein leeres Default-Objekt schreibt weiterhin das
bitgleiche Schema 1; vorhandene Schema-1-Dateien laden mit leeren Marks/Revision
0. Nur tatsaechlich vorhandene Marks fuehren zu Schema 2: ein vierter Abschnitt
im gleichen CRC-geprueften, atomaren Envelope; keine Sidecar-Datei, kein neuer
Wallet-, Story- oder Frostmaskenbesitzer. Die Netzwerk-Profil-ID aendert sich
nicht. `LoadedGlobalCheckpoint.object_marks` wird zusammen mit der Welt
installiert; veraltete Objekt-Darstellungscaches invalidieren.

Schema 2 speichert maximal 262144 geordnete Marks und eine Revision, mit
festen 30-Byte-Records und einem vor Allocation geprueften 12-Byte-Header;
Floats behalten ihre Bits. Vegetations-IDs werden ueber tatsaechliche generierte
Anker ihrer exakten groben Zelle validiert, Gebaeude ueber `place_village` im
exakten eingefrorenen Layout und Seed. Weder beliebige IDs aus dem Wertebereich
noch nicht erzeugte Slots, Roads, falscher Seed oder unbekannte Dorf-ID sind
zulässig. Bestehende `GlobalObjectMarks::from_snapshot` validiert endliche und
begrenzte lokale Koordinaten/Radien, Reihenfolge, Menge und Duplikate.

Das atomare Ueberschreiben/Warm-Resume verweigert aeltere Revision, verlorene,
verschobene, verkleinerte oder umsortierte fruehere Marks sowie Schema-2-zu-1
Downgrade. Neue Marks werden je Objekt angehaengt; eine vergroessere bestehende
Marke braucht eine hoehere Revision. Visuelle Marks duerfen sich beim selben
bezahlten Quell-/Host-Frontier aendern, ohne eine Zahlung zu erzeugen.
Cold-Start-Rollback ohne vertrauenswuerdigen frueheren Anker bleibt prinzipiell
nicht belegbar, wie bei bestehenden Checkpoints.

Fokussierter CPU-Test `actual_seeded_roof_tree_marks_atomic_v1_v2_story_and_host_frontier`
liest GLB-Surface-Punkte des real erzeugten Dachs und Baumkronenmodells (bei
sparse checkout: `FOREST_OBJECT_MARK_ASSET_ROOT` auf echte gestagte Assets setzen).
Die Marks werden als Persistenzfixture aufgebaut, nicht als vorgetaeuschter
Schuss oder neue Kontaktautoritaet. E245 besitzt die echte Ray-/Contact-Abnahme.
Erwartet: lokalisierte lesende Coverage, bitgleiche v1-Leerrepräsentation,
exakte v2-Wiederherstellung mit Story- und Host-Frontier, monotoner atomarer
Nachfolger, no-clobber bei Rollback sowie gepruefte malformed/unknown IDs und
Laengen. Native Save-/Rejoin- und Renderer-Installation bleiben eigene Gates.
CPU-Nachweis: **3/3 bestanden, 56,82 s** (direkter rustc-Link gegen den
vorhandenen gemeinsamen Bevy-Cache, echte gestagte GLBs). Objekt-Paket: 2309
Byte Schema 1, 2389 Byte Schema 2, Dach seed42/village353/slot1, Baum-ID
37814272, Source 1 unveraendert. Exakte Marken, Coverage, Wallet/Masken-/Story-
und Host-Frontier, Rollback verweigert. Beide vorherigen Baseline-Tests weiterhin
gruen, darunter echte Paid-/Zero-Receipt-/Rejoin-Pruefung bei Source 32.
Session-Anschluss: `GlobalSessionBridge` besitzt die typisierten Marks direkt
in Solo/Host, liest sie aus `LoadedGlobalCheckpoint` und speichert sie ueber den
neuen Capture-Hook. Ein Guest hat keine eigene Mark-Autoritaet. F5-Rejoin-
Einbindung und native Renderer-/Heat-Takt-Aufrufstelle bleiben separat zu pruefen.