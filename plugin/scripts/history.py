#!/usr/bin/python3
"""Local listening history for Omarchy-Qobuz, in one SQLite file."""

import argparse
import json
import os
import sqlite3
import sys
from contextlib import closing
from datetime import datetime
from pathlib import Path

SCHEMA_VERSION = 1
SCHEMA = """
CREATE TABLE plays (
    id INTEGER PRIMARY KEY,
    started_at INTEGER NOT NULL CHECK (started_at > 0),
    artist TEXT NOT NULL,
    title TEXT NOT NULL,
    album TEXT NOT NULL,
    duration_ms INTEGER NOT NULL CHECK (duration_ms >= 0),
    played_ms INTEGER NOT NULL CHECK (played_ms >= 0),
    track_url TEXT NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    UNIQUE (started_at, artist, title)
);
CREATE INDEX plays_started_at ON plays (started_at);
"""
TEXT_FIELDS = ("artist", "title", "album", "track_url")
NUMBER_FIELDS = ("started_at", "duration_ms", "played_ms")
MAX_TEXT_LENGTH = 1000
MAX_LIMIT = 1000


def database_path() -> Path:
    state_home = os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state"
    return Path(state_home) / "omarchy-qobuz" / "history.db"


def connect(path: Path) -> sqlite3.Connection:
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    connection = sqlite3.connect(path, timeout=10)
    connection.row_factory = sqlite3.Row
    with connection:
        # Taking the write lock first keeps two writers from both creating it.
        connection.execute("BEGIN IMMEDIATE")
        version = connection.execute("PRAGMA user_version").fetchone()[0]
        if version == 0:
            for statement in SCHEMA.split(";"):
                connection.execute(statement)
            connection.execute(f"PRAGMA user_version = {SCHEMA_VERSION}")
        elif version != SCHEMA_VERSION:
            raise SystemExit(f"history: {path} was written by a newer version")
    return connection


def parse_play(text: str) -> dict:
    try:
        play = json.loads(text)
    except json.JSONDecodeError as error:
        raise SystemExit(f"history: not valid JSON: {error}") from error
    if not isinstance(play, dict):
        raise SystemExit("history: expected a JSON object")
    for field in TEXT_FIELDS:
        if not isinstance(play.get(field), str):
            raise SystemExit(f"history: {field} must be text")
    for field in NUMBER_FIELDS:
        if type(play.get(field)) is not int:
            raise SystemExit(f"history: {field} must be a whole number")
    return {field: play[field][:MAX_TEXT_LENGTH] for field in TEXT_FIELDS} | {
        field: play[field] for field in NUMBER_FIELDS
    }


def add(text: str) -> None:
    play = parse_play(text)
    with closing(connect(database_path())) as connection, connection:
        connection.execute(
            """INSERT OR IGNORE INTO plays
                   (started_at, artist, title, album, duration_ms, played_ms, track_url)
               VALUES (:started_at, :artist, :title, :album, :duration_ms, :played_ms, :track_url)""",
            play,
        )


def recent(limit: int) -> list[dict]:
    path = database_path()
    if not path.exists():
        return []
    with closing(connect(path)) as connection:
        rows = connection.execute(
            """SELECT started_at, artist, title, album, duration_ms, played_ms, track_url
               FROM plays ORDER BY started_at DESC, id DESC LIMIT ?""",
            (limit,),
        )
        return [dict(row) for row in rows]


def limit_argument(text: str) -> int:
    if not text.isdecimal() or not 1 <= int(text) <= MAX_LIMIT:
        raise argparse.ArgumentTypeError(f"must be from 1 to {MAX_LIMIT}")
    return int(text)


def main() -> None:
    parser = argparse.ArgumentParser(prog="omarchy-qobuz history", description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("add").add_argument("play", help="the play as a JSON object")
    listing = commands.add_parser("list")
    listing.add_argument("--limit", type=limit_argument, default=20)
    listing.add_argument("--json", action="store_true")
    commands.add_parser("path")
    arguments = parser.parse_args()

    if arguments.command == "add":
        add(arguments.play)
    elif arguments.command == "path":
        print(database_path())
    elif arguments.json:
        json.dump(recent(arguments.limit), sys.stdout, ensure_ascii=False)
        print()
    else:
        for play in recent(arguments.limit):
            started = datetime.fromtimestamp(play["started_at"]).strftime("%Y-%m-%d %H:%M")
            print(f"{started}  {play['artist']} — {play['title']}")


if __name__ == "__main__":
    main()
