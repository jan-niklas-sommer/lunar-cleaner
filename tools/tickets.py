"""Liest die Markdown-Tickets und lokale Worktrees. Verändert weder Git noch Dateien."""

import argparse
from graphlib import TopologicalSorter
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
FEATURE_COMPLETE = {"erledigt", "abnahmebereit"}
COLLECTION = "E238"


def load():
    cards, needs, states, owners, deferred = {}, {}, {}, {}, {}
    for path in sorted((ROOT / "tickets").glob("E[0-9][0-9]*.md")):
        key = path.stem
        text = path.read_text(encoding="utf-8")
        fields = dict(re.findall(r"^- \*\*(\w+)\*\* (.+)$", text, re.M))
        if not text.startswith(f"# {key} · ") or not {"Status", "Braucht", "Dateien"} <= fields.keys():
            raise SystemExit(f"{path.name} – Kopf unvollständig")
        if fields["Status"] not in {"offen", "erledigt", "optional", "pausiert", "abnahmebereit"}:
            raise SystemExit(f"{path.name} – unbekannter Status")
        cards[key] = text
        states[key] = fields["Status"]
        needs[key] = [] if fields["Braucht"] == "-" else fields["Braucht"].split()
        if states[key] == "abnahmebereit":
            if key == COLLECTION or fields.get("Sammelabnahme") != COLLECTION:
                raise SystemExit(f"{path.name} - abnahmebereit braucht Sammelabnahme {COLLECTION}")
            if not fields.get("Restnachweis") or not fields.get("Featurebeleg"):
                raise SystemExit(f"{path.name} - Featurebeleg und konkreter Restnachweis erforderlich")
            deferred[key] = COLLECTION
        if states[key] == "offen":
            for name in re.findall(r"`([^`]+)`", fields["Dateien"]):
                if name in owners:
                    raise SystemExit(f"{name} ist doppelt vergeben an {owners[name]} und {key}")
                owners[name] = key
    if deferred:
        if COLLECTION not in cards or states[COLLECTION] == "erledigt":
            raise SystemExit(f"{COLLECTION} muss fuer delegierte Pflichtnachweise offen bleiben")
        needs[COLLECTION] = sorted(set(needs[COLLECTION]) | deferred.keys())
    for key, deps in needs.items():
        if missing := set(deps) - cards.keys():
            raise SystemExit(f"{key} – unbekannte Abhängigkeiten {sorted(missing)}")
    TopologicalSorter(needs).prepare()
    return cards, needs, states


def active_worktrees():
    result = subprocess.run(
        ["git", "worktree", "list", "--porcelain"], cwd=ROOT, capture_output=True,
        encoding="utf-8", errors="replace", check=True,
    )
    return {key.upper() for key in re.findall(
        r"^branch refs/heads/feature/(e\d+)$", result.stdout, re.M | re.I
    )}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("id", nargs="?", help="Einzelauftrag ausgeben, etwa E06")
    mode.add_argument("--ziel", type=str.upper, help="Nur dieses Ziel und seine Vorgänger")
    parser.add_argument("--alle", action="store_true", help="Auch wartende und erledigte Tickets")
    args = parser.parse_args()
    cards, needs, states = load()
    active = active_worktrees()
    scope = set(cards)
    if args.ziel:
        if args.ziel not in cards:
            parser.error(f"Unbekanntes Ziel {args.ziel}")
        scope = {args.ziel}
        for key in reversed(list(TopologicalSorter(needs).static_order())):
            if key in scope:
                scope.update(needs[key])
        done = sum(states[key] == "erledigt" for key in scope)
        deferred = sum(states[key] == "abnahmebereit" for key in scope)
        print(f"Ziel {args.ziel} · {done} von {len(scope)} Tickets erledigt; "
              f"{deferred} feature-complete mit Sammelabnahme; {len(scope)-done-deferred} sonstige")
    if args.alle and not args.ziel:
        done = sum(state == "erledigt" for state in states.values())
        deferred = sum(state == "abnahmebereit" for state in states.values())
        print(f"Gesamt: {len(states)}; voll abgenommen: {done}; feature-complete: {deferred}; sonstige: {len(states)-done-deferred}")
    shown = 0
    for key, text in cards.items():
        if key not in scope:
            continue
        pending = [dep for dep in needs[key] if states[dep] not in FEATURE_COMPLETE]
        status = states[key]
        if status == "abnahmebereit":
            status = f"feature-complete; {COLLECTION} offen"
        if status == "offen":
            if key in active:
                status = "in Arbeit"
            elif pending:
                status = "wartet auf " + " ".join(pending)
            else:
                status = "bereit"
        if args.id:
            if key == args.id.upper():
                print(f"{status} · feature/{key.lower()}\n\n{text}")
                return
        elif args.alle or status in {"bereit", "in Arbeit"}:
            print(f"{text.splitlines()[0][2:]:60}  {status}")
            shown += 1
    if args.id:
        parser.error(f"Unbekanntes Ticket {args.id}")
    if not shown:
        print("Keine aktiven oder freien Tickets. Details mit --alle.")


if __name__ == "__main__":
    if sys.platform == "win32" and not sys.stdout.isatty():
        sys.stdout.reconfigure(encoding="utf-8")
    main()
