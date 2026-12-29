# E263 - optionaler Host-Werkzeug-Beobachtungskanal V13 (Phase A)

**Stand:** ausschliesslich begrenzter Codec als Source. Keine Aktivierung,
kein weiterer Gameplay-Owner, kein Test/Build/Netzwerk/GPU-Lauf. V11-Hauch,
V12-Compact und alle alten Wire-Formate bleiben unveraendert. Das Feldbuch
und die Verbindung verhandeln V13 erst nach dem realen Owner-Anschluss.

## Unveraenderte Autoritaet, getrennte Wire-Version

`global_remote_tools_wire.rs` definiert einen getrennten optionalen
`FSTNET01`-Header mit Version 13, bestehender verbindlicher Empfaenger-
SessionBinding, eindeutiger Richtung, exakt begrenzter Postcard-Huelle
(Gast <=128 B, Host <=1024 B inklusive Header). Nur Subscribe vom Gast;
Ready/Unsupported/Frame vom Host. Die generischen V1-5-Paketdecoder lehnen
V13 vor Body-Decode ab. V11 bleibt Hauch-only, V12 benutzt seinen bestehenden
separaten Compact-Frost-Codec. Keine Aenderung alter Discriminants, keine
Befehle, Ansprueche, Eingaben oder Wallet-Operationen in V13.

`RemoteHostToolStamp` nennt die echte Host-Session, tatsaechliche
Ausruestungsgeneration, Index optional (None = Hauch/nicht verfuegbar),
kanonische Source-Frontier und bestaetigten Owner-Frame. `RemoteHostToolsFrame`
traegt hoechstens vier zusammenhaengende feste `Option<RemoteHostToolEvent>`-
Slots. Keine beliebig grosse Liste, kein Replay-Archiv. Jedes sichtbare Event
nennt separat dieselbe echte Selection-Generation und denselben Index, damit
alter Launch nach Shopwechsel nicht als neues Werkzeug gelesen wird.
Index 0 ist dem bestehenden V11-Hauch exklusiv vorbehalten.

- Direct 1..9 benoetigt den echten akzeptierten Host-Command/Source und dessen
  vorhandenes Kamera-/Kontakt-Read. NoContact ist absichtlich nicht enthalten:
  der lokale Host-Direktpfad besitzt dafuer keinen akzeptierten kanonischen
  Befehl, und lokale Klangaktivitaet ist kein bezahlter oder sichtbarer Treffer.
- Configured 10..13 benoetigt Originallifecycle mit Launch-Command/Source,
  Serial, echter Mount-Generation und bestehender Owner-Zeit/Phase. ActivationOnly
  hat keine Position/keinen erfundenen Einfluss. Ground-Terminal muss den echten
  separaten Host-Receipt (Host-Session, Source, Command) nennen, Object-Terminal
  bestehende Source/Markrevision. Kein kuenftiger Source-Wert, kein falscher
  Empfaenger-/Initiator-Wechsel. Bereits vorhandene V9/V10-Shape-Checks werden
  ausschliesslich strukturell wiederverwendet, nie als Gast-Command oder
  Equipment-Grant. Ein Local-Host-Geraet wird nicht als Gast-Ausruestung gespeichert.
- Auswahlmismatch, mehrfacher Direct, widersprechende Launch-Serials und
  unkanonisch gelochte Slots lehnen ab. Ein Started und passendes Terminal im
  selben Frame duerfen nur in echter zeitlicher Reihenfolge erscheinen.
  Ein Terminal eines frueheren Launches benoetigt spaeter auf Empfaengerseite
  den echten zuvor beobachteten Started-Datensatz; der Codec erfindet ihn nicht.

## Reale Phase B/C - bewusst noch nicht aktiviert

- Separate begrenzte optionale Transportqueue, nur explizit verhandeltes V13,
  reale aktuelle Gast-Bindung. Nie bezahlte Daten/Control/Story/V11 verdraengen.
  Optische Frame-Stempelung nach realem Host-Shop/Owner-Frame, Fehler- und
  Selection-Recheck; Generation nur bei echter Auswahl aendern, None bei
  unbekanntem/ungeeignetem wirklichem Geraet. Kein zweiter Owner-Takt.
- Echter kanonisch akzeptierter Host Direct-Read und vorhandene configured
  Launch-/Terminal-Tokens, Ground-Due-Receipt und aktuelle Objektmarkrevision
  exakt binden. Die bis dahin reinen `HostConfiguredEffects`-Metadaten fuer
  Gaeste auch fuer tatsaechliche lokale Host-Owner-Lifecycles ableiten, kein
  geschaetztes Ereignis aus Delta oder Input. Kein neuer Command fuer
  Direct-NoContact. Nur aktuelle, einmalig verbrauchte Beobachtungen, kein
  Nachspielen alter/unsichtbarer Events nach Ausruestungswechsel oder Pause.
- Gast akzeptiert erst eigene echt angewandte autoritative Host-Delta-Tupel
  derselben Bindung (auch bei V12), aktuellen Welt-/Source-/Frame-/Equip-Stand,
  exakten Ground-/Object-Beweis und vorhandenen Started-Gate. Keine Bootstrap-/
  ACK-/Rejoin- oder Configuration-Paketverwechslung. Optische Selection-Lease
  und aktueller Original-Remote-Avatar/Tool/Outlets sind keine Gameplay-Uhr.
- Das eine bereits vorhandene Remote-Originalmodell und feste SharedToolEffects-
  Slots, Original-PCM und begrenzte Remote-Stimme erst mit dem gleichen
  authentifizierten Read anschliessen. Keine unsichtbare Art aus dem falschen
  Akteur, kein echtes Kontaktbild bei fehlendem aktuellem Read. V11 bleibt
  alleiniger Reverse-Hauch.

Unausgefuehrte Quellregressionen: die direkte erlaubte Indexmenge, kein Dry-
Fallback, falsche aktuelle Selection, doppelte/gelochte Slots; tatsaechlicher
struktureller configured Ground-Tuple, falsche Host-Session/Future-Source und
Started/Terminal-Reihenfolge; Wire-Version/Richtung/Binding/Bound und Trennung
von V11/V12/generischem Packet. Keine tatsaechliche Freigabe behauptet. E250
spaeter echte optische/nicht-opportunistische Zwei-PC-Probe, Upgrade/Shop/Swim/
LOD/Pause/Rejoin und Source-/Mark-Lifecycle-Gates mit vorhandenen Budgets.
