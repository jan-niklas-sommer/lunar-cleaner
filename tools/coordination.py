"""Git-backed coordination board. No automatic git writes or gameplay changes."""
from __future__ import annotations

import argparse
import datetime as dt
import json
from pathlib import Path, PurePosixPath
import re
import sys
import uuid

ROOT = Path(__file__).resolve().parents[1]
BOARD = ROOT / "docs" / "koordination"
TEAMS = ("doti", "kernteam")
STATES = ("working", "blocked", "ready")
KINDS = ("offer", "request", "handoff", "notice")


def now():
    return dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds")


def scope_path(value):
    value = value.replace("\\", "/").strip().rstrip("/")
    path = PurePosixPath(value)
    if not value or path.is_absolute() or ":" in value or any(p in ("..", ".") for p in value.split("/")) or any(c in value for c in "*?[]"):
        raise ValueError(f"Invalid repo-relative scope: {value!r}")
    return path.as_posix().casefold()


def overlaps(a, b):
    a, b = scope_path(a), scope_path(b)
    return a == b or a.startswith(b + "/") or b.startswith(a + "/")


def empty(team):
    return {"team": team, "capacity": 6, "reported_at": None, "claims": [], "messages": [], "acks": []}


def load_board(directory=BOARD):
    return {team: json.loads((directory / f"{team}.json").read_text(encoding="utf-8-sig")) for team in TEAMS}


def validate(board):
    claims = []
    messages = {}
    for team in TEAMS:
        data = board[team]
        if data.get("team") != team or data.get("capacity") != 6:
            raise ValueError(f"Invalid owner/capacity in {team}.json")
        slots = set()
        for claim in data["claims"]:
            task = claim["task"]
            if not re.fullmatch(r"[A-Z0-9][A-Z0-9_-]*", task):
                raise ValueError(f"Invalid task id {task}")
            if claim["state"] not in STATES or not claim["scopes"] or not claim["note"].strip():
                raise ValueError(f"Incomplete claim {task}")
            for path in claim["scopes"]:
                scope_path(path)
            slot = claim["slot"]
            if claim["state"] == "working":
                if not isinstance(slot, int) or slot not in range(1, 7) or slot in slots:
                    raise ValueError(f"Duplicate/invalid active slot: {team}/{slot}")
                slots.add(slot)
            elif slot is not None:
                raise ValueError(f"Non-working claim must free its slot: {task}")
            for other_team, other in claims:
                if task == other["task"]:
                    raise ValueError(f"Duplicate reservation {task}: {other_team} vs {team}")
                for a in claim["scopes"]:
                    for b in other["scopes"]:
                        if overlaps(a, b):
                            raise ValueError(f"Overlapping scopes: {team}/{task}:{a} vs {other_team}/{other['task']}:{b}")
            claims.append((team, claim))
        for message in data["messages"]:
            ident = message["id"]
            if ident in messages or message["to"] not in TEAMS or message["to"] == team or message["kind"] not in KINDS or not message["text"].strip():
                raise ValueError(f"Invalid message: {ident}")
            messages[ident] = (team, message)
    for team in TEAMS:
        acks = board[team]["acks"]
        if len(acks) != len(set(acks)):
            raise ValueError(f"Duplicate acknowledgements: {team}")
        for ident in acks:
            if ident not in messages or messages[ident][1]["to"] != team:
                raise ValueError(f"Acknowledgement not addressed to {team}: {ident}")
    return claims, messages


def save_team(board, team, directory=BOARD):
    validate(board)
    board[team]["reported_at"] = now()
    target = directory / f"{team}.json"
    temporary = target.with_suffix(".json.tmp")
    temporary.write_text(json.dumps(board[team], ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    temporary.replace(target)


def claim(board, team, task, slot, scopes, note):
    board[team]["claims"].append({"task": task.upper(), "slot": slot, "state": "working", "scopes": scopes, "note": note, "updated": now()})
    validate(board)


def set_state(board, team, task, state, slot, note):
    row = next((r for r in board[team]["claims"] if r["task"] == task.upper()), None)
    if row is None:
        raise ValueError(f"No own reservation {task}")
    row.update(state=state, slot=slot, note=note, updated=now())
    validate(board)


def release(board, team, task):
    rows = board[team]["claims"]
    if not any(r["task"] == task.upper() for r in rows):
        raise ValueError(f"No own reservation {task}")
    board[team]["claims"] = [r for r in rows if r["task"] != task.upper()]


def post(board, team, to, kind, text, commit=None):
    ident = f"{team}-{uuid.uuid4().hex[:12]}"
    board[team]["messages"].append({"id": ident, "to": to, "kind": kind, "text": text, "commit": commit, "at": now()})
    validate(board)
    return ident


def ack(board, team, ident):
    if ident not in board[team]["acks"]:
        board[team]["acks"].append(ident)
    validate(board)


def status(board):
    claims, messages = validate(board)
    for team in TEAMS:
        active = {r["slot"] for r in board[team]["claims"] if r["state"] == "working"}
        if board[team].get("reported_at") is None:
            print(f"\n{team}: not reported yet; capacity unknown.")
        else:
            print(f"\n{team}: {len(active)}/6 working; free: {', '.join(map(str, sorted(set(range(1,7))-active))) or '-'}")
        for row in board[team]["claims"]:
            print(f"  {row['task']:22} {row['state']:8} slot={row['slot']} {row['note']} ({row['updated']})")
        unread = [(i, s, m) for i, (s, m) in messages.items() if m["to"] == team and i not in board[team]["acks"]]
        for ident, sender, msg in unread:
            print(f"  INBOX {ident} from {sender} [{msg['kind']}] {msg['text']} (commit {msg['commit'] or '-'})")
    print("\nTickets: python tools/tickets.py --alle (official statuses only there).")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    sub = p.add_subparsers(dest="cmd", required=True)
    sub.add_parser("status")
    sub.add_parser("validate")
    def command(name):
        q = sub.add_parser(name)
        q.add_argument("team", choices=TEAMS)
        return q
    q = command("claim"); q.add_argument("task"); q.add_argument("--slot", required=True, type=int); q.add_argument("--scope", action="append", required=True); q.add_argument("--note", required=True)
    q = command("state"); q.add_argument("task"); q.add_argument("state", choices=STATES); q.add_argument("--slot", type=int); q.add_argument("--note", required=True)
    q = command("release"); q.add_argument("task")
    q = command("post"); q.add_argument("to", choices=TEAMS); q.add_argument("kind", choices=KINDS); q.add_argument("text"); q.add_argument("--commit")
    q = command("ack"); q.add_argument("id")
    args = p.parse_args()
    try:
        board = load_board()
        validate(board)
        if args.cmd == "status": status(board); return
        if args.cmd == "validate": print("Board OK; no overlapping reservations or slots."); return
        if args.cmd == "claim": claim(board, args.team, args.task, args.slot, args.scope, args.note)
        elif args.cmd == "state": set_state(board, args.team, args.task, args.state, args.slot, args.note)
        elif args.cmd == "release": release(board, args.team, args.task)
        elif args.cmd == "post": print(post(board, args.team, args.to, args.kind, args.text, args.commit))
        elif args.cmd == "ack": ack(board, args.team, args.id)
        save_team(board, args.team)
        print("Local board updated. Fetch, validate, commit and normal fast-forward push before starting a new claim.")
    except (ValueError, KeyError, OSError, TypeError) as exc:
        p.exit(2, f"Coordination error: {exc}\n")


if __name__ == "__main__":
    if sys.platform == "win32" and not sys.stdout.isatty():
        sys.stdout.reconfigure(encoding="utf-8")
    main()
