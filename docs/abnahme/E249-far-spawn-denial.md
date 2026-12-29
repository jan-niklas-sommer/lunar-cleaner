# E249 – Abgelehnter HD-Gastspawn beendet nicht den Host

Der explizite unabhängige HD-Bewegungspfad erlaubt dem vorhandenen Host,
sich außerhalb des bisherigen Nahbereichs zu bewegen. Ein späterer Gast
besitzt noch keine bestätigte Figur. Sowohl der echte behaltene Gastkontakt
als auch der echte festgelegte Ersatz-Spawn werden weiterhin durch die
vorhandene kanonische Support-Prüfung und das originale aktuelle Nahfeld
geprüft. Insbesondere gibt es keinen willkürlichen Teleport zum Host.

Nur wenn die bereits authentifizierte Verbindung bei der tatsächlichen
Stütz-/Bewegungsaufnahme `InvalidSpawn` liefert, kein unbekannter
Quellfehler vorliegt und die vorbereitete Support-Aufnahme erfolgreich
zurückgenommen wurde, ist das Ergebnis `PeerConnectAdmission::Denied`.
Im ausgewählten unabhängigen HD-Pfad darf ausschließlich dieser ordentliche
Fall zu einer verbindungslokalen Ablehnung werden. Der historische Pfad
behält seine bisherige Behandlung; fremde Identity, ungültige aktuelle
Quelle, Bewegungs-/Support-Fault oder fehlerhaftes Rollback bleiben Fehler.

Der vorhandene Lebenszyklus verarbeitet denselben authentifizierten Poll
weiter in Reihenfolge. Ausschließlich weitere Bewegungsnachrichten der
abgelehnten Binding werden verworfen. Ein neuer tatsächlicher Connect oder
Disconnect ersetzt diese temporäre Ablehnungsfrontier, niemals eine fremde
Socket-Lifetime. Ist die abgelehnte Binding am Ende noch die tatsächlich
aktive, muss sie exakt zum ausgewählten aktuellen Host-Router passen und
es darf keine aufgenommene Gastfigur existieren. Der vorhandene UDP-freie
TCP-Link schließt nur diese tatsächliche Verbindung über `close_current`,
verwirft deren Aim/optionale Leselanes und lässt Listener, Host-Frost,
Wallet, tatsächliche Quellsequenz und Weltuhr unangetastet. Die aktuelle
Binding im zurückgegebenen Frame wird erst nach realem Close entfernt;
keine erfundene Disconnect-Nachricht und kein verborgenes Rollback eines
bereits kanonisch aufgezeichneten Befehls. Eine angezeigte Warnung ersetzt
in diesem Fall den bisherigen globalen Host-Fault. Keine neue Gastfigur,
keine Pose-/Optik-/Shop-/Heizfreigabe. Ein späterer neuer Ticket-Connect
mit tatsächlichem körperlichem Spawn-Nachweis bleibt möglich.

Prüfstatus: statische Quelle/API und Diff-Hygiene, kein lokaler Build oder
Testlauf. Gemeinsame E250-Abnahme auf dem Kollegen-PC: Host mehr als 10 m
vom festen Spawn entfernt, neuer Gast und erneut verbundener ehemals ferner
Gast ohne aktuellen Nachweis werden abgelehnt; Host läuft und kann weiter
spielen/speichern. Kein Gastkörper/-hit/-Kauf; tatsächlicher alter Socket
ist beendet. True near Spawn bei späterer neuer Verbindung, unveränderte
alte Profile, kein Überschreiben neuer Binding bei mehreren Poll-Events,
und echte Quell-/Owner-Faults bleiben fatal. Ursprünglichen Save-Frost- und
Wallet-Frontier vor/nach tatsächlich abgelehntem Verbindungsversuch messen,
nicht bloß diese Beschreibung als Nachweis verwenden.
