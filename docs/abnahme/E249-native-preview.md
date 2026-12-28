# E249 – isolierter nativer Save/Neustart (Teilabnahme)

Waldplanet-Prototyp, keine alte Welt/kein User-Spielstand verändert. Zweimal tatsächlich gestarteter Bevy-Prozess nacheinander (RTX 2070 SUPER Vulkan, 1440x900), beide Exit 0, keine ERROR/Panic-Meldungen. Erster Prozess mit regulärem Startwerkzeug: [Hauch](E249-preview-reload/01-first-thaw.png), 34 reguläre Impulse, [bezahlter Feuerstein](E249-preview-reload/02-earned-purchase.png). Extra Testdatei 18.242 Bytes, SHA256 B1A4CBB9CDBA9148DE6E05108F86A3866C4AEB233949B7098CAB941A7668E8EB. Außerhalb des Repos isoliert, kein bestehender Save überschrieben.

```
E249_NATIVE_SAVE area=0.339189521 balance=0.039189521 selected=feuerstock
FOREST_LOAD_OK area=0.339189521 balance=0.039189521 selected=feuerstock fine_cells=14
E249_NATIVE_RESTORE area=0.339189521 balance=0.039189521 selected=feuerstock duplicate_m2=0 identical_mask=true
```

[Wiederhergestellte echte Spielansicht](E249-preview-reload/03-restored.png): ursprünglicher 11-cm-Hauch weiterhin sichtbar, Fortschritt, Teamkasse und bezahltes Werkzeug korrekt. Feinmaske aus kanonischem Save rekonstruiert, nahes Geometrie-Nachladen begrenzt (12 Zellen/Frame). Nicht der alte Volume-Save. F5 nur mit explizitem `FOREST_SAVE_PATH` (`.forest-preview`), `FOREST_LOAD=1` liest ausschließlich diesen Slot beim Spielstart; keine implizite Migration. Ein Spielstart mit geändertem Weltprofil oder nicht passenden Wirtschaftswerten wird abgelehnt.

Separat CPU-Verträge für Host-Delta/Rejoin, Story und Gebietspartition vorbereitet. E249 bleibt offen: echte simultane Host/Gast-Spielprozesse und Save/Rejoin unter Last sowie E248 Integration fehlen. Nicht als vollständige Produktion oder Qualitätsabnahme ausgeben.
