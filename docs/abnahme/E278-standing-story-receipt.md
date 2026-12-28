# E278 – Stehender Bodenkontakt und Story-Beleg

## Fehler / Ursache

Im tatsächlichen Solo-Session-Test konnte der Bodenkontakt durch die bereits bestehende E278-Stehreichweite des Atems aus normaler Augenhöhe korrekt bezahlt werden. Die danach synchron beobachtende Story verwarf jedoch einen Abstand oberhalb der nominellen Werkzeugreichweite. Das führte zu auseinanderlaufendem Story-/Geldstand, obwohl die autoritative Frostmutation korrekt war.

## Umsetzung (9f482fe3)

- `GroundReachWitness` ist ein lokaler, typisierter Nachweis mit privaten Varianten; kein Netzwerk- oder Speicherformat. Die gewöhnliche Variante bleibt strikt auf die nominale Reichweite begrenzt. Ein erweiterter Bodenbeleg kann nur aus dem tatsächlichen, bereits auf Hindernisse geprüften Boden-Kontakt der beiden erlaubten kurzen Gesten entstehen. Die vorhandene Stehreichweite wird aus nominalem Puls, vertrauenswürdiger Augenhöhe (bestehende Kappung), Körperraum-Ursprung und Blickrichtung neu abgeleitet. Abstand, abwärts gerichteter Strahl, Kontaktpunkt auf dem Strahl und radiale Kontaktrichtung werden überprüft.
- Beide realen `GlobalHeatReceipt`-Erzeuger (`global_heat.rs` und `global_object_heat.rs`) erstellen den Nachweis **vor** einer Frost-/Geldmutation. Es wird kein zusätzlicher Puls erzeugt. Der Story-Adapter prüft diesen Beleg zusätzlich zu den unveränderten Budget-, Radius-, Delta-, Vorzustands- und Frontierbedingungen. Der nominale `HeatPulse` bleibt unverändert. Objektkontakt verbleibt bei der strikt nominalen Reichweite; bestehende Hindernislogik, Eisbudget, Auszahlungsautorität und Wiederholungslogik ändern sich nicht.

## CPU-Belege

- Tatsächlicher `examples/forest_global_story_cpu.rs`, direkt gegen vorhandene E:-Cache-Bibliotheken gelinkt, mit getracktem `assets/balancing.toml`. 3/3 Story- und 3/3 globale Heat-Tests erfolgreich.
- `E278_STANDING_STORY nominal_m=0.5 contact_m=1.570000122 paid_area_m2=0.009975696 story_sequence=1 forged_rejected=true replay_zero=true`. Der nominale Bodentest verfehlt und erhält null Belege; stehender Atem auf derselben realen R2000-Welt erhält exakt einen Quittungsbeleg. Geld-/Flächenfrontier entsprechen dem kanonischen Delta, Checkpoint erfolgreich. Nachweisersatz durch nominalen Beleg, nicht unterstütztes Werkzeug, Blick nach oben, ungültige Augenhöhe, nachträglich veränderter Kontaktpunkt, nominelle Pulsreichweite und übergroßer Abstand werden verworfen. Unveränderte Quittung reproduziert keinen zusätzlichen Ertrag.
- Bestehender echter Story-Test: `E248_GLOBAL_REAL_RECEIPTS village=353 villages=24 sequence=3 authority_m2=0.019953408 story_m2=0.019953000 wallet=0.019953408 first_lights=true habitable=true replay_zero=true rejoin=true`. Der bisherige vollständige Dorf-Meilenstein-Test und die bestehende Frost-/Budget-/Doppelkontakt-/Blocker-Testgruppe bleiben grün.

## Restnachweis

Der separate, tatsächliche gemischte Solo-Session-Test (Dachkontakt, Wiederholung, Speichern und stehender Bodenkontakt) muss denselben Commit im verbundenen Runtimepfad erneut prüfen. Kein eigener GPU-Start durchgeführt, laufende Homebase-Spielprobe nicht berührt. Keine visuelle oder subjektive Freigabe aus CPU-Nachweisen ableiten.

Nachlauf des identischen bereits gelinkten CPU-Executables: **50/50 Tests erfolgreich in 50,33 s**, inklusive Weltlayout mehrerer Seeds, exaktem Story-Endspiel, Progression, Regionalbelegen, Terrain und Frost-Snapshots.
