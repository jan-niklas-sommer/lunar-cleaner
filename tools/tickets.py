"""Liest die Markdown-Tickets und lokale Worktrees. Verändert weder Git noch Dateien."""

import argparse
from graphlib import TopologicalSorter
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
# Source-complete is an implementation dependency, not a passed acceptance.
FEATURE_COMPLETE = {"erledigt", "abnahmebereit", "codefertig"}
COLLECTION = "E238"  # historical proof only
ACTIVE_COLLECTION = "E250"
DEFAULT_GOAL = "E250"
ACTIVE_FROM = 241


def is_historical(key):
    return int(key[1:]) < ACTIVE_FROM


def collection_for(key):
    return COLLECTION if is_historical(key) else ACTIVE_COLLECTION


def load():
    cards, needs, states, owners, deferred = {}, {}, {}, {}, {}
    isolated_review = set()
    for path in sorted((ROOT / "tickets").glob("E[0-9][0-9]*.md")):
        key = path.stem
        text = path.read_text(encoding="utf-8")
        fields = dict(re.findall(r"^- \*\*(\w+)\*\* (.+)$", text, re.M))
        if not text.startswith(f"# {key} · ") or not {"Status", "Braucht", "Dateien"} <= fields.keys():
            raise SystemExit(f"{path.name} – Kopf unvollständig")
        if fields["Status"] not in {"offen", "erledigt", "optional", "pausiert", "abnahmebereit", "codefertig"}:
            raise SystemExit(f"{path.name} – unbekannter Status")
        cards[key] = text
        states[key] = fields["Status"]
        needs[key] = [] if fields["Braucht"] == "-" else fields["Braucht"].split()
        if states[key] == "codefertig" and is_historical(key):
            raise SystemExit(f"{path.name} - codefertig nur fuer den aktiven Waldplanet")
        if states[key] in {"abnahmebereit", "codefertig"}:
            collection = collection_for(key)
            if key == collection or fields.get("Sammelabnahme") != collection:
                raise SystemExit(f"{path.name} - {states[key]} braucht Sammelabnahme {collection}")
            if not fields.get("Restnachweis") or not fields.get("Featurebeleg"):
                raise SystemExit(f"{path.name} - Featurebeleg und konkreter Restnachweis erforderlich")
            deferred[key] = collection
            if fields.get("Pruefgruppe") == "isoliertes-testfeld":
                if key != "E286" or collection != ACTIVE_COLLECTION:
                    raise SystemExit(f"{path.name} - isolierte Testfeldpruefung nur E286")
                isolated_review.add(key)
        if states[key] == "offen":
            for name in re.findall(r"`([^`]+)`", fields["Dateien"]):
                owner_key = (is_historical(key), name)
                if owner_key in owners:
                    raise SystemExit(f"{name} ist doppelt vergeben an {owners[owner_key]} und {key}")
                owners[owner_key] = key
    for collection in set(deferred.values()):
        if collection not in cards or states[collection] == "erledigt":
            raise SystemExit(f"{collection} muss fuer delegierte Pflichtnachweise offen bleiben")
        needs[collection] = sorted(set(needs[collection]) | {key for key, c in deferred.items() if c == collection and key not in isolated_review})
    for key, deps in needs.items():
        if missing := set(deps) - cards.keys():
            raise SystemExit(f"{key} – unbekannte Abhängigkeiten {sorted(missing)}")
        if not is_historical(key) and any(is_historical(dep) for dep in deps):
            raise SystemExit(f"{key} – Waldplanet darf keine historischen Abhängigkeiten haben: {deps}")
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


def dependency_scope(goal, needs):
    scope = {goal}
    for key in reversed(list(TopologicalSorter(needs).static_order())):
        if key in scope:
            scope.update(needs[key])
    return scope


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("id", nargs="?", help="Einzelauftrag ausgeben (E01–E240 nur historisch)")
    mode.add_argument("--ziel", type=str.upper, help="Nur dieses Ziel und seine Vorgänger")
    mode.add_argument("--abnahme", action="store_true", help="Konkrete offene Sammelpruefungen der implementierten Waldtickets")
    mode.add_argument("--gesamt", action="store_true", help="Alle aktiven Waldtickets einschliesslich separater Testfelder")
    parser.add_argument("--alle", action="store_true", help="Auch wartende und erledigte Tickets im aktiven Ziel E250")
    parser.add_argument("--historisch", "--archiv", action="store_true", help="Archiv E01–E240, keine Arbeitsaufträge")
    args = parser.parse_args()
    cards, needs, states = load()
    if args.abnahme:
        if args.historisch or args.alle:
            parser.error("--abnahme ist die aktuelle Wald-Sammelliste")
        scope = {key for key in cards if not is_historical(key)}
        waiting = [key for key in sorted(scope, key=lambda x: int(x[1:]))
                   if states[key] in {"codefertig", "abnahmebereit"}]
        print(f"Sammelabnahme E250 - {len(waiting)} implementierte Tickets mit Pflichtpruefungen; kein PASS")
        for key in waiting:
            fields = dict(re.findall(r"^- \*\*(\w+)\*\* (.+)$", cards[key], re.M))
            group = " / isolierte Probe" if fields.get("Pruefgruppe") == "isoliertes-testfeld" else ""
            print(f"{key} [{states[key]}{group}] {fields['Featurebeleg']}: {fields['Restnachweis']}")
        print("Gemeinsamer Ablauf: docs/abnahme/aufgeschobene-pruefungen.md")
        return

    if args.gesamt:
        if args.historisch:
            parser.error("--gesamt gilt nur fuer aktive Waldtickets")
        scope = {key for key in cards if not is_historical(key)}
        goal = "Waldplanet gesamt"
    elif args.id:
        key = args.id.upper()
        if key not in cards:
            parser.error(f"Unbekanntes Ticket {args.id}")
        if is_historical(key):
            print(f"HISTORISCH / KEINE ZUTEILUNG · {states[key]}\n\n{cards[key]}")
            return
        if args.historisch:
            parser.error("--historisch gilt nur für historische Tickets")
        scope = {key}
        goal = None
    else:
        goal = args.ziel or (None if args.historisch else DEFAULT_GOAL)
        if goal and goal not in cards:
            parser.error(f"Unbekanntes Ziel {goal}")
        if args.historisch and goal and not is_historical(goal):
            parser.error("--historisch gilt nur für historische Ziele")
        if args.historisch or (goal and is_historical(goal)):
            scope = dependency_scope(goal, needs) if goal else {key for key in cards if is_historical(key)}
            print("HISTORISCH / KEINE ZUTEILUNG · Aktives Hauptspiel: E250")
            counts = {state: sum(states[key] == state for key in scope) for state in sorted(set(states.values()))}
            print(f"Archiv {'Ziel '+goal if goal else 'E01–E240'} · {len(scope)} Tickets · "+", ".join(f"{n} {state}" for state, n in counts.items()))
            for key, body in cards.items():
                if key in scope:
                    print(f"{body.splitlines()[0][2:]:60}  historisch · {states[key]}")
            return
        scope = dependency_scope(goal, needs)

    active = active_worktrees()
    if goal:
        done = sum(states[key] == "erledigt" for key in scope)
        deferred = sum(states[key] == "abnahmebereit" for key in scope)
        code = sum(states[key] == "codefertig" for key in scope)
        print(f"Ziel {goal}: {done} von {len(scope)} Tickets voll abgenommen; "
              f"{deferred} abnahmebereit; {code} codefertig (Pflichtpruefungen offen); "
              f"{len(scope)-done-deferred-code} sonstige/offene Umsetzung. "
              f"{done+deferred+code} von {len(scope)} implementiert.")
    shown = 0
    for key, body in cards.items():
        if key not in scope:
            continue
        pending = [dep for dep in needs[key] if states[dep] not in FEATURE_COMPLETE]
        status = states[key]
        if status == "codefertig":
            status = f"codefertig; Pflichtpruefungen in {collection_for(key)} offen"
        if status == "abnahmebereit":
            status = f"feature-complete; {collection_for(key)} offen"
        if status == "offen":
            if key in active:
                status = "in Arbeit"
            elif pending:
                status = "wartet auf " + " ".join(pending)
            else:
                status = "bereit"
        if args.id:
            print(f"{status} · feature/{key.lower()}\n\n{body}")
            return
        if args.alle or args.gesamt or status in {"bereit", "in Arbeit"}:
            print(f"{body.splitlines()[0][2:]:60}  {status}")
            shown += 1
    if not shown:
        print("Keine aktiven oder freien Waldplanet-Tickets. Details mit --alle.")


if __name__ == "__main__":
    if hasattr(sys.stdout, "reconfigure") and not sys.stdout.isatty():
        sys.stdout.reconfigure(encoding="utf-8")
    main()
