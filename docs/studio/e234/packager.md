# E234: Originalbeilagen im Windows-Playtestpaket

**Teilabnahme Verpackung, Quellstand 9a7e1f7.** Die Vorher-/Nachher-Zahlen beziehen sich auf dieselbe Git-Assetmenge; nicht auf unterschiedliche Spielversionen. Die Schutzgrenze für Review-/Demomodus, Spielstände und Wertungen ist ein separater Kernteam-Auftrag. Dieser Beleg schließt E234 nicht.

| Ausgeliefertes Material | Beibehaltene, originalgetreue Nachweise |
| --- | --- |
| Fira Sans Regular/Bold und Fira Mono Medium | `assets/fonts/QUELLE.md` nennt bevy_feathers 0.20.0 als Quelle. Der Sans- und der Mono-Lizenztext werden getrennt unter ihren referenzierten Namen beigelegt: `FiraSans-License.txt`, `FiraMono-License.txt`. Die drei Schriften und beide Textdateien stimmen im Arbeitscheckout bytegenau mit den SHA-256 im [E188-Quellnachweis](../e188/proof/prepare.json) überein. |
| Engine-SFX | `assets/audio/CREDITS.md` → `engines/CREDITS.md` → `tools/firing_order/upstream/LICENSE`. Nur dieses eine Original außerhalb von `assets/` wird aus dem Quellbaum ergänzt; keine Generatoren oder Toolverzeichnisse. Die Quellen erwähnen eine Bedingung für die *Quellweitergabe*; der Text liegt vorsorglich bei, nicht als Behauptung, die WAVs seien Fremdaufnahmen. |
| Natur, UI, Material- und Modellfamilien | Bestehende `assets/nature/README.md` und `manifest.toml` mit Autoren, URLs, CC0-Belegen und Originalhashes; Katalog-/SVG-Credits, Engines und die bereits vorhandenen Projektlizenzkopien bleiben erhalten. Zur tatsächlich mitgelieferten Equipment-Raster-, Modell- oder Trim-Familie zusätzlich ihre vorhandene Original-README, z. B. das Fira-Zitat der Stationsdecals. Der Natur-Quellnachweis unterscheidet ausdrücklich die belegte öffentliche CC0-Erklärung von einer nicht vorliegenden separaten Originaldatei. |
| Cargo-Abhängigkeiten | Unveränderter Sammler für Originale, benannte Standardtexte und Quellenhinweise. Keine erfundenen Lizenztexte, kein Download, keine Rechtsfreigabe zur Veröffentlichung. |

Keine neue Manifestversion: Der bestehende Build hasht weiterhin **jede** Datei mit Größe und SHA-256 für das Inventar. Kopien der neuen Beilagen werden wie andere Paketassets zusätzlich gegen die eingelesenen Quelldateien geprüft. Das isolierte Prüfskript kennt die Pflichtbeilagen unabhängig vom Inventar. Ein Paket ist nicht deshalb vollständig, weil eine Datei *und* ihre Manifestzeile fehlen.

## Reproduzierbare lokale Prüfung

PowerShell 7, leerer neuer Nachweisordner:

```powershell
$proof = Join-Path $env:TEMP ('e234-package-rules-' + [guid]::NewGuid().ToString('N'))
pwsh -NoProfile -File tools/studio/build/Test-PackageRules.ps1 -ProofDirectory $proof
Get-Content (Join-Path $proof 'rules-summary.json')
```

Lauf vom 27.12.2026: **815 → 834** geplante Dateien, **0** vorherige entfernt; 2 OFL-Originale, 1 Firing-Order-MIT-Datei, 16 Familien-READMEs hinzu. Unverändert **183 GLB-Ressourcenbeziehungen**. **Neun** Originaldateien im kleinen Testpaket bytegeprüft, ein echtes behaltenes MIT-Original durch die Cargo-Beilagenpipeline; **18** inventarisierte Dateien plus Manifest im ZIP. Unveränderte Fixture, ZIP-Einträge und frische Entpackung bestanden. Fünf ungültige Pfade, eine längengleiche Byteänderung, eine zusätzliche Datei und ein fehlender Fira-Mono-Lizenztext *auch bei neu geschriebenem, um die Zeile gekürztem Manifest* wurden abgewiesen. Die wiederhergestellte Fixture bestand erneut.

Das kleine Testpaket ist absichtlich **kein ausführbares Spiel**. Ein normaler Start des echten, neu gepackten Windows-Binärpakets ist getrennt nachzuweisen. Es wurde hier weder ein bestehendes Paket verändert noch eines hochgeladen.