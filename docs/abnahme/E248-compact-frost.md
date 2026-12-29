# E248/E247 – kompakte kanonische Frost-Indizes (Quellphase)

## Tatsächlicher Architekturfehler

Der aktuelle feine Waldplanet hat Auflösungsstufe 262144 Zellen je
Würfelfläche, Kantenlänge 16 Zellen je Kachel und deshalb 16384² Kacheln je
Fläche, **1.610.612.736** insgesamt. Bei R=2000m entspricht eine volle Kachel
höchstens ca. 0,059605 m², sechs Flächen entsprechen rund 50,265 km².
Eine einzeln gespeicherte Clear-Markierung je aufgetauter Kachel kann somit
bei der bisherigen Obergrenze von einer Million Snapshot-Kacheln nicht
annähernd das Spielziel erreichen (höchstens ca. 0,119 % des Planeten).
Einfach höhere Byte-/Kachellimits einzusetzen würde den Speicherbedarf
nicht grundsätzlich lösen.

## Erste isolierte Quelle

`src/forest_planet/frost_clear_runs.rs` implementiert exakt die Menge
vollständig freier Kacheln als kanonische, maximal zusammengefasste,
halb-offene Morton-Intervalle pro FrostFace. Gemischte skalare Kacheln
gehören **nicht** in den Index. Kein zweiter sichtbarer/physischer Zustand.

- Fläche und Kachelkoordinaten bleiben unverändert. Einfügen einer Kachel
  kostet logarithmische Suche plus höchstens die zwei angrenzenden Zeilen;
  bewiesene ganze Intervalle/ausgerichtete Quadrate lassen sich ohne
  Kacheliteration vereinigen. Der Rückgabewert zählt ausschließlich neu
  repräsentierte Kacheln, ist niemals eine Flächen- oder Geldquittung.
- Streng geordnete, disjunkte und nicht aneinandergrenzende Zeilen erlauben
  vorab validiertes Restore, exakte Zugehörigkeit, monotone Nachfolger und
  den nächsten nicht vollständig freien Kachelindex ohne Vollscan.
  Zusätzliche geprüfte Morton-Code-/Kachelschlüssel, Intervall-/Quadrat-
  Schnittabfragen und lokal begrenzte erste Lücke ermöglichen später den
  disjunkten Mixed-Index auf demselben Morton-Raster und exakte
  Regional-/Renderer-Prüfungen ohne globalen Snapshot.
- Maximale ausgerichtete Quadrate zerlegen dieselben Intervalle disjunkt
  zur späteren analytischen Kugelfläche über bestehende Chart-Integrale.
  Kein Entfernen/Interpolieren von Frostwerten, keine Gameplayfreigabe.
- Eine komplett freie feine Kugel hat nur sechs Zeilen/sechs Quadrate.
  Beliebig fragmentierte Muster sind weiterhin teuer; Bytes-/Zeilenlimits
  und ggf. seitenweise Übertragung bleiben notwendige separate Gates.

## Weitere tatsächliche Integration (noch offen)

1. **Quellimplementiert, noch ohne produktive Aktivierung:** `FrostSurface::new`
   behält den alten BTreeMap-Speicher; `new_compact` wählt ausdrücklich
   die disjunkte kanonische `TileStore`-Variante aus ClearRuns und
   Morton-indizierten Mixed-Blättern. Scalar-/Tile-/BeforeTiles-Queries,
   tatsächliche Zell-/Clear-Mutation und monotones Merge lesen dieselbe
   Autorität. Kein zweiter gespeicherter Scalarzustand. Die alte
   V1/V2-Snapshot-Reihenfolge und Blatt-Deltaquittungen bleiben
   unverändert. Nur der explizit kompakte budgetierte Brush überspringt
   jetzt nach kanonischem Clear-Nachweis ganze ausgerichtete Teilbäume,
   auch beim lokalen Annulus. Geometrisch vollständig enthaltene
   Teilbäume behalten die ursprüngliche Reihenfolge positiver Tiles;
   maximal 400000 ausgegebene Tile-Kandidaten bzw. 3200000 kompakte
   Traversierungsknoten vor Mutation. Nichtbudgetierter Hit-/Frost-Fallback
   und Legacy-Kandidatenalgorithmus bleiben unverändert. Keine künstliche
   Zunahme von bezahlter Fläche, kein Überspringen von Mixed.
2. **Quellimplementierter innerer Codec-Datentyp:** eigenständiges
   `CompactFrostSnapshot` statt Variant in `FrostTileState`/`ThawDelta`.
   Begrenzte Erfassung, Preflight von Zeilen, Mixed-Längen/Bytes, Sortierung
   und Disjunktheit vor Map-Allokation; exakte Clear-/Mixed-Monotonie beim
   Nachfolger. Kompakte Flächenmessung nutzt analytische disjunkte Quadrate
   und kompensierte Summe der echten Mixed-Skalare. Explizites
   `try_legacy_snapshot` lehnt kompakte Speicherung ab; der alte
   infallible Legacy-Wrapper ist nur für alte Aufrufer gültig. Kein Aufblähen
   in Milliarden Marker. **Noch offen**: neue explizite produktive
   Profilidentität und äußerer Save-/Checkpoint-/Koop-Codec mit
   Predecode-Grenzen, keine automatische Migration. Keine Aktivierung des
   neuen Modus solange äußere Legacy-Snapshot-Aufrufer ihn nicht typgerecht
   behandeln.
3. **Quellimplementiert:** `compact_frost_codec.rs` kodiert den tatsächlichen
   ausgewählten Compact-Store in einem festen, unabhängigen 40-Byte-Header
   mit Magic FRCMP001, Schema, exakter Shape, Counts und Checksumme. Neun
   Bytes je Clear-Intervall, neun plus exakt Kachelkantenquadrat je Mixed.
   64 MiB harte Grenze zusätzlich zu caller-seitigen Zeilen-/Bytegrenzen.
   Vor Row-Allokation: Form, erwartete echte Shape, exakte Framelänge,
   Checksumme, feste Feldgrenzen, kanonische Reihenfolge, Mixed-Skalare,
   und disjunkte Clear/Mixed-Punkte (binäre Suche direkt in validierten
   Raw-Run-Bytes). Kein variabler fremder Vec-Length-Decode, keine
   Rückübersetzung zur alten Blattkodierung. Die vollständige Fine-Kugel
   hat genau 94 Byte Codec-Frame (ohne äußeren Save/Coop-Container).
4. **Quellimplementierte physische Projektion, noch ohne produktiven
   Verbraucher:** `RegionPartition::project_compact_regions` misst
   maximale disjunkte Clear-Quadrate anhand des vorhandenen geometrischen
   Block-/Owner-Nachweises, rekursiv nur bei mehrdeutigen Grenzen, und
   tatsächliche Mixed-Skalare. Prüfung von Zellzahlen, kanonischer Fläche
   sowie derselben `credited_for`-Kapazität/Rundungs-/Final-Unit-Regel.
   Kompensierte Summen je echter Region; unveränderte alte Summenordnung.
   Ausgabe sind ausschließlich read-only physische Regionszeilen, kein
   `ConfirmedThawReceipt`, keine neue Source-Sequence, kein Aufruf von
   `RegionAccumulator::apply`, keine Auszahlung. Save-/Story-Consumer
   müssen diese Projektion mit ihren echten gespeicherten Frontiers und
   tatsächlichen Wallet/Story-Werten vergleichen.
5. **Quellimplementierter Replica-Unterbau, ohne aktuelles Einschalten:**
   `replica.rs` benutzt dieselbe einzelne tatsächliche Host-Apply-,
   Command-/Peer-Frontier-, History- und Blatt-Delta-/AreaReceipt-Route.
   Der Legacy-Flächenwert bleibt exakt das bisherige f64-Addieren. Nur
   der ausdrücklich gewählte Compact-Host/Gast benutzt die versionierte
   kompensierte PaidArea-Frontier (Wert+Korrektur) aus
   `compact_paid_area.rs`; positive tatsächliche Rezepte fortschreiben,
   echte Nullbefehle lassen beide Bits unverändert. Kein Rechnen eines
   zweiten Payouts, keine neue Fach-Quittung. Echte neue positive
   `AreaReceipt` enthält optional das gebundene Before/After hierfür.
   Legacy-Host-Konstruktor und Snapshot-/Join-/Resync-Aufrufer können
   Compact nicht still benutzen. Neuer Compact-Host nur aus echter
   unberührter FrostSurface; fortgeschrittene Authority nur aus
   exaktem gebundenem Restore, keine gespeicherte Fläche bei Source 0.
   Compact-Gast verifiziert dieselbe Rechnung vor tatsächlichem Leaf-Merge;
   Duplicate/ACK zahlt nie. Compact-Rejoin prüft exakten monotonen
   Clear-/Mixed-Nachfolger (gleiche Sequenz auch umgekehrt plus identische
   PaidArea-Bits), neue Sequenz erlaubt keinen erneuten Frost.
   `compact_replica_codec.rs` ist der separate feste FRCREP01-Frame:
   72-Byte-Kopf mit World/Epoch/Source/Wert/Korrektur/Peer-Count/Frost-Länge
   und Checksumme, höchstens 64 feste 24-Byte-Peerfrontiers, danach der
   bereits begrenzte tatsächliche FRCMP001-Frostframe. Vor variabler
   Allokation echte erwartete WorldIdentity, Shape, Counts, Länge,
   Checksumme, monotone Peerfrontiers und Source-Summe; derselbe
   validierte Frost wird detached konsumiert. Keine zweite mutable
   FrostSurface, kein ReplicaSnapshot mit ausgedehnten Leafs.
   **Quellimplementierter Wallet-Unterbau:** `ForestEconomy` speichert
   weiterhin nur einen tatsächlichen Area-Wert als einzige Einnahmebasis.
   Optionale Compact-Korrektur ist ausschließlich die numerische
   Rundungsrest-Metadaten derselben Summe; der Legacy-Default addiert
   weiterhin exakt wie bisher. Expliziter neuer Compact-Normal-Wallet
   nur im unberührten Startzustand. Solo `record_area` benutzt dieselbe
   kompensierte Rechenquelle wie die Replica. Der neue Host-Adapter
   `record_compact_confirmed_receipt` verlangt echten positiven
   Receipt und exakt passende Before-/After-Frontier-Bits, prüft dieselbe
   Rechenformel, schreibt den einen Wallet nur einmal; Zero/Duplicate/ACK
   bleiben keine Zahlung. Compact-Restore nur detached mit tatsächlicher
   unveränderter Tool-Subtotal-Prüfung und exact persistierter Korrektur,
   alter Restore kann keine laufende frische Korrektur zurücksetzen.
   Für kleine positive Receipts wird eine vorhandene positive
   Aufwärtsrundung gegebenenfalls erst abgetragen, ohne den angezeigten
   bereits gezahlten Wert rückwärts zu bewegen. Keine absolute
   Rest-Toleranz, die winzige fremde Fortschrittswerte überschreiben
   könnte. Der unveränderte tatsächliche `ForestWallet::validate_catalog`
   Validator ist lediglich für künftige getrennte Compact-Metadaten
   crate-intern zugänglich (kein synthetisches Legacy-FrostSnapshot).
   **Offen:** ausdrückliche unveränderliche neue Compact-World-Profile/
   Native-Session-Auswahl und authentifizierter Transport, tatsächliche
   produktive Host-/Solo-Owner-Aufrufe und atomarer äußerer
   Save-/Extended-Checkpoint-Codec einschließlich bereits bezahlter
   externer Ledger-Belege; GuestStory-Stamp/Validierung. Alte V1–V9 bleiben
   unverändert, keine automatische Migration. Optionaler Story-Blick bei
   veraltetem Frost bleibt verborgen.
6. **Quellimplementierter CompactGlobalCheckpoint-Core für echte
   Tool-only-Normal-Authority, noch ohne produktive Aktivierung:** neues
   FRGLBCM1 mit eigenem 84-Byte-Kopf, Schema, ausgewählter
   Configured-Flag, exakter neuer gesalzener Authority-Profile-ID über
   tatsächlich gefrorene bestehende Begriffe, Source, kompakter
   Korrektur (Flächenwert nur einmal im tatsächlichen ForestWallet),
   fünf festen Sektionslängen/Checksumme. Vor Dekodierung exakte
   Gesamt-/Sektionsgrenzen; tatsächliche WorldIdentity/ForestWallet-
   Metadaten max. 64 KiB, bestehendes begrenztes StorySnapshot,
   maximal 64 feste echte Peerfrontiers ohne zweite Frost-/Paid-Kopie,
   bestehende feste ObjectMark-Kodierung, tatsächlicher begrenzter
   FRCMP001-Frostframe. Codec prüft tatsächliche normal/configured-
   Katalogidentität und unabhängig ermittelte Profil-/Terrain-/Layout-
   Identität, erwartete Host-/Solo-Rolle/World/Source. Capture leiht
   exakt die echte FrostSurface, Host-Zeiger und aktueller Source/Paid-
   Frontier müssen identisch sein. Physische Regionsvalidierung prüft
   gegen tatsächliches StorySnapshot zusätzlich exakte Scalar-Step-
   Counts, Regionsflächen und gleiche vorhandene Final-Unit-Regel;
   keine synthetische Deltaquittung. Restore verbraucht eine detached
   CompactFrostSurface und den frischen tatsächlichen Tool-Katalog,
   prüft Tool-Subtotal und exakt persistierte Korrektur, rekonstruiert
   Wallet ohne Replay, actual Story/Objects und höchstens eine
   Solo-/Host-Authority. Der separate `LoadedCompactGlobalCheckpoint`
   gibt eine explizite `LoadedCompactAuthority` und echte Compact-
   Replica-Metadaten zurück, niemals den Legacy-Leaf-Resume-Typ.
   Auch die historische Legacy-ReplicaSnapshot-Abfrage kann einen
   versehentlich übergebenen Compact-Host nicht expandieren. Echte externe Spending-Beträge werden in
   diesem eigenständigen Einstieg ausdrücklich abgewiesen, bis der
   tatsächliche V5-/Extended-Ledger seine opake bezahlte Proof-
   Schnittstelle integriert. Keine erfundene leere Legacy-Maske.
   Alte GlobalSave-/GlobalCheckpoint-Byteformate bleiben unverändert;
   Wallet-Metadaten/Config-Indexvalidation teilen die bereits
   vorhandenen echten Validatoren.
   **Quellimplementierte atomare Slot-API:** ausschließlich explizite
   `.forest-globe-compact-checkpoint`-Endung + FRGLBCM1, alte
   `.forest-globe-checkpoint`-Pfade bleiben unverändert. Ein einziges
   vollständiges Save, keine parallele Legacy-Datei/Sidecar. Gemeinsame
   bisherige bounded no-clobber/atomic Publish-Quelle akzeptiert die
   ausdrücklich gewählte Codec-Endung; Kandidat wird aus tatsächlichem
   Capture kodiert, vollständig detached dekodiert und exakt gegen die
   Aufnahme geprüft; echter Tool-only-Wallet recapture ohne Replay.
   Vor Überschreiben des alten Slots derselbe tatsächliche alte
   Decode-/Wallet-Beleg, exakter monotone Clear/Mixed-Nachfolger,
   Profile/World/Rolle/Epoch/Source/Owned/Spend/Catalog, Story-Regionen
   und Progression, bestehender objektmarkierter sowie Peer-/Session-
   Frontierschutz. Bei exakt gleicher physischer Maske bleiben
   bezahlte Value/Korrektur-Bits und regionale kumulative Rest-Bits
   selbst über neuere Null-Source-Commands identisch; gleiche Source
   erlaubt keine neue Frost-/Story-Änderung. Warm-Resume vergleicht
   den letzten vertrauenswürdigen tatsächlichen Capture, nicht eine
   bloße Flächenanzeige. Kein alter Parser oder stilles Überschreiben.
   **Explizite Compact-Solo-Core-Auswahl:** Die bestehenden
   GlobalSessionControls- und GlobalSessionBridge-Konstruktoren bieten
   fresh_compact_solo / resume_compact_solo; genau eine tatsächliche
   SessionAuthority::Solo besitzt FrostSurface, Economy, Story und
   Objektmarken. Neue Compact-Wallet-Rundung beginnt nur am leeren
   kanonischen Owner; Restore übernimmt die exakt persistierte bezahlte
   Frontier einschließlich Korrektur. Der vorhandene F5-/Initial-Save-
   Einstieg routet das ausdrücklich ausgewählte Profil in denselben
   atomaren Compact-Slot; Legacy-Capture lehnt ihn ab. Es gelten
   1000000 Clear-Intervalle, 200000 Mixed-Blätter, 50 MiB Mixed-Bytes und
   das harte Datei-Codec-Limit. Nur Normal direktes Tool-only-Profil
   ohne externe Rewards; kein künstlicher Extended-Owner, kein
   zeit-/station-/fleet-V5-Reset, kein stilles Upgrade des Standardprofils.
   **Native interne Quellauswahl:** Der bestehende Feldbuch-Einstieg
   akzeptiert ausschließlich die Kombination FOREST_FIELDBOOK=1,
   FOREST_FIELDBOOK_COMPACT_SOLO=1 und FOREST_FIELDBOOK_EXTENDED=0 (oder
   ungesetzt), mit explizitem privaten
   FOREST_BOOK_COMPACT_SOLO_SLOT=...forest-globe-compact-checkpoint.
   Keine neue sichtbare Welt/kein zusätzlicher Modus; dieselbe
   Solo-Start-/Continue-/F5-/Leave-/Map-/Input-Kette. Nur tatsächlich
   ausgewähltes Compact-Profil und eigener regulärer Slot werden
   gespeichert oder fortgesetzt, Initialpublikation wie bisher ohne
   Überschreiben. Host/Join sind im expliziten Kandidaten deaktiviert,
   abweichende Rollen, HD-/Normal-Plan, Extended oder Netzwerk-Scope
   abgewiesen. Historische Standardauswahl und alte Dateiformate werden
   nicht auf Compact migriert. Der Slot-Suffix allein aktiviert nichts.
   Kein nativer Lauf/kein Abnahmebeleg in diesem Schritt. Compact
   Host/Gast und produktive Extended-Owner-Auswahl bleiben nicht angebunden.
   **Shared Extended-Vorbereitung:** Die bestehenden V3/V4/V5-Wrapper
   verwenden jetzt dieselben privaten, speicherunabhängigen
   ExtendedSections- und Frame-Reader-Helfer. Historische Core-Bytes,
   Abschnittsreihenfolge, Schemata, Längen und Checksumme bleiben
   unverändert. Der geborgte Frame prüft alle Grenzen, danach erst
   den ausgewählten realen Core und die gebundenen Domänen.
   Dieselbe Capture-Prüfung verlangt exakte World-/Slot-/Frame-/
   Pointer-/Kontostands-/Region-/Scene-Witnesses; dieselbe Restore-
   Prüfung ermittelt im detached echten Frost den opaken
   ValidatedExternalSpend, bevor die Wallet wiederhergestellt wird.
   Der nachfolgende gemeinsame Rank-/Stats-Abgleich und monotone
   Ledger-/Garage-/Station-/Industry-/Zeit-Successor werden nicht
   neu nachprogrammiert. Noch kein Compact-Extended-Codec, kein
   aktiviertes Profil, keine leere Legacy-Maske, kein zweiter Owner.
   Bestehende V3/V4/V5-Tests bleiben als Quellregressionen erhalten;
   kein Lauf in dieser Phase.
   **Quellimplementierter Compact-Extended-Slot:** Eigenständige
   .forest-globe-compact-extended-checkpoint-Endung, FRGLBCEX-
   Umschlag und FRCMEXT1-Kern; die alten V3/V4/V5- und standalone
   FRGLBCM1-Leser akzeptieren diese Dateien ausdrücklich nicht.
   Ein eigenes unveränderliches Profilsalz bindet die bereits
   ausgewählten originalen Normal-HD-/Stations-/Fleet-/Industrie-/
   Forschungs-/Zeit-Terme, kein neuer Gameplaymodus und keine
   Netzwerkfreigabe. Gemeinsame typisierte Abschnitte werden vor
   tatsächlicher Wallet-Restaurierung auf dem echten detached
   Compact-Frost mit denselben Ledger-/Source-/Scene-Prüfungen
   validiert. Der private opake ExternalSpend-Beleg autorisiert
   genau dieselbe alte Rundungs-/Subtotal-Arithmetik; der Compact-
   Wallet-Restore behält die tatsächlichen Paid-Correction-Bits und
   prüft alle persistierten Wallet-/Balance-Bits. Kein Replay
   von Fahrzeug-/Station-/Forschungskäufen, keine leere Legacy-Maske.
   Echte Rang-/Stats-/Industrie-/Zeit-Rekonstruktion bleibt dieselbe.
   Atomare Neuanlage/Ersetzung verwendet den vorhandenen gemeinsamen
   bounded Publisher, prüft vollständig den abgetrennten Candidate,
   seine exakte Core-Maske und typisierten Roundtrip sowie vor
   Ersetzung die vorhandene vorherige Szene/Station-Quelle und
   beide monotone Core-/Ledger-Nachfolger. Cold und Warm-Resume
   auf explizit eigene Slots quellimplementiert. Der neue Codec
   ist mit dem tatsächlichen ExtendedSessionOwner und der bestehenden
   GlobalSessionBridge quellimplementiert verbunden. Expliziter frischer
   oder detached restaurierter Compact-Extended-Solo-Owner verwendet
   dasselbe Bewegungs-/Kamera-/Heat-/Objekt-/Wallet-/Story-/Fixed-Time-
   und Industrie-/Forschung-/Fleet-Ledger; keine zweite Welt. Die
   ursprünglichen Normal-/Original-HD- und vorbereiteten Stationsprofile
   werden mit exakt denselben eingefrorenen Termen konstruiert.
   Immutable Compact-Auswahl, tatsächliche Maskenrepräsentation und
   Paid-Correction-Frontier müssen übereinstimmen; Host/Guest bleiben
   abgewiesen. Save/SaveNew teilen die bisherige geschlossene Frame-/
   Fleet-/Garagen-/Stationsquarantäne und routen ausschließlich den
   explizit ausgewählten Owner in den neuen separaten atomaren Slot;
   historische Leaf-Capture lehnt Compact ab. Bei echter Compact-
   Stationsquarantäne versiegelt der ephemere Wallet-Guard auch die
   exakte Paid-Correction; ausschließlich die opake aktuelle Native-
   Station-/Fleet-/HD-Witness kann eine Freigabe-Prüfung liefern.
   Native Auswahl/Start, reale Wiederaufnahme und Endabnahme bleiben
   separat, keine Standardprofilumstellung. Keine CPU-/GPU-/Dateilauf-
   oder native Abnahme in diesem Schritt.
   **Separater optionaler Compact-Story-Quellpfad:** FRSTORC1
   bleibt ausdrücklich außerhalb des bestehenden FRSTORY1/V7-Routers,
   ohne aktuelle Host/Gast-Verhandlung oder Aktivierung. Eine
   unabhängig verifizierte Compact-StoryWireContext/IInbox-Auswahl
   bindet exakt das tatsächliche SessionBinding und die bestätigte
   Frost-Source-Sequence. Der komplette physische Stamp liest
   kanonische gemergte Morton-Intervalle und echte Mixed-Skalarbytes
   geborgt, niemals Legacy-Snapshot oder eine Million gezählter
   logischer Clear-Tile-Marker. Begrenzung auf 250000 Intervalle,
   125000 Mixed-Tiles, 32 MiB Mixed-Bytes und maximal eine Million
   analytische ausgerichtete Teilquadrate; extrem fragmentierte
   optionale Anfrage bleibt explizit ohne View, keine Fake-Map.
   Die reale Compact-Region-Projektion validiert exakte Skalarzahlen,
   Regionen-/Outside-Flächen und vorhandene Fractional-Unit-Regeln,
   der echte PreviewStory-Restore behält alle bisherigen Progression-
   und Frontier-Prüfungen. Kein fiktiver RegionalDelta, kein Pay oder
   Aufbau eines zweiten live Region-Accumulators. Die Compact-View
   nutzt das bereits unabhängig verifizierte Layout/Region-Rezept.
   Historische Wire-Bytes, Magic, Payload, QoS und V7-Router bleiben
   unverändert; falsche Compact-Kreuzung wird vor Snapshot abgelehnt.
   Quellregression enthält echte Compact-Host-/Guest-Quittung,
   bezahlte Vorher/Nachher-Bits, stale View und komplette feine
   Kugel aus sechs ClearRuns mit echter physischer Regionsprojektion.
   Keine Ausführung in diesem Schritt.
7. Native Rendering-/History-Pfade separat auf tatsächliche lokal relevante
   Kacheln begrenzen: aktuell wird bei Guest-Deltas ein globales Snapshot-
   History-Budget von 16384 Kacheln getroffen; die kumulative Render-
   Dirty-Menge kann bei 400000 eindeutigen Kacheln anstoßen. Ein
   kompakter Index allein behebt diese Pfade nicht.
8. Verbleibende kleine Restflächen im Kartenziel nicht mit visuell bereits
   erwachtem 98-%-Dorf verwechseln. Nächste tatsächliche unfreie Kachel
   liefert lediglich kanonische Suchreihenfolge, kein nächstes geografisches
   Ziel. Alle positiven Skalare und Restfläche bleiben echte Autorität.

## Belege und Restnachweis

Diese Quelle enthält Regressionen für sämtliche 4×4-Masken, doppelte
Einfügungen, beidseitige Zusammenfassung, fehlerhafte Restores,
Monotonie, exakte quadratische Partition, ungefüllten Cursor und
exakte lokale Schnitt-/Lückenabfragen über sämtliche Intervalle eines 8×8-Tests und
sechs Vollflächen bei echter feiner Auflösung. Der erste reine
Indexbaustein ist getrennt von laufenden älteren Froständerungen abgelegt;
der Speicher/Scalaranschluss in thaw.rs ist jetzt quellimplementiert.
Zusätzliche Quellregressionen vergleichen echte Legacy-/Compact-Quittungen
und Vorher-Witnesses, Merge/Overlap, Restore/Overlap-Abweisung sowie
sechs Vollflächen bei echter Fine-Auflösung ohne globale Blattallokation,
94-Byte-Fixed-Codec, strukturelle Raw-Decode-Fehler, tatsächliche Leaf-Replica-/Receipt-/Duplicate-/Zero-/Rejoin-Regressionsquelle, numerischer Rest-Randfall und exakte Wallet-/Detached-Restore-Quellregressionen sowie exakte kompakte
tatsächlicher Tool-only-Host-Checkpoint mit positiver echter Receipt und Rejoin-Roundtrip-Quellregression, Regionsprojektion gegen kleinen unabhängigen Scalar-Oracle und analytische
Fine-Vollkugel mit echter kleiner Regionsgrenze.
Quellregressionen decken zusätzlich den budgetierten Legacy-/Compact-
Vergleich bei überlappendem Clear/Mixed und zwei Nullquittungs-
Brushes auf vollständig freier feiner Kugel ohne Expansion ab.
Ausführung, Native-Profilnachweis, Extended-/Koop-Einbindung und
vollständige Produktprüfung sind noch ausstehend. Kein Test-/Laufzeit-/Performance-PASS in diesem Schritt.
E247/E248/E249/E250 bleiben offen.
