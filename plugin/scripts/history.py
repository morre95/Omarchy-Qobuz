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

SCHEMA_VERSION = 2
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
    skipped INTEGER NOT NULL DEFAULT 0 CHECK (skipped IN (0, 1)),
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
        elif version == 1:
            connection.execute("ALTER TABLE plays ADD COLUMN skipped INTEGER NOT NULL DEFAULT 0 CHECK (skipped IN (0, 1))")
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
    if type(play.get("skipped", False)) is not bool:
        raise SystemExit("history: skipped must be a boolean")
    return {"skipped": play.get("skipped", False)} | {field: play[field][:MAX_TEXT_LENGTH] for field in TEXT_FIELDS} | {
        field: play[field] for field in NUMBER_FIELDS
    }


def add(text: str) -> None:
    play = parse_play(text)
    with closing(connect(database_path())) as connection, connection:
        connection.execute(
            """INSERT OR IGNORE INTO plays
                   (started_at, artist, title, album, duration_ms, played_ms, track_url, skipped)
               VALUES (:started_at, :artist, :title, :album, :duration_ms, :played_ms, :track_url, :skipped)""",
            play,
        )


def imported_tracks(connection: sqlite3.Connection) -> list[dict]:
    """Optional one-time snapshot. Never infer play times or play counts."""
    if not connection.execute(
        "SELECT 1 FROM sqlite_master WHERE type='table' AND name='zbq_recent'"
    ).fetchone():
        return []
    rows = connection.execute(
        """SELECT track_id, title, artist, album, observed_at
           FROM zbq_recent ORDER BY position LIMIT 1000"""
    )
    return [dict(track_id=str(key), title=title, artist=artist, album=album, observed_at=stamp)
            for key, title, artist, album, stamp in rows]


def recent(limit: int, skips: bool = False, imported: bool = False) -> list[dict]:
    path = database_path()
    if not path.exists():
        return []
    with closing(connect(path)) as connection:
        if imported:
            return imported_tracks(connection)[:limit]
        rows = connection.execute(
            """SELECT started_at, artist, title, album, duration_ms, played_ms, track_url
               FROM plays WHERE skipped = ? ORDER BY started_at DESC, id DESC LIMIT ?""",
            (skips, limit),
        )
        return [dict(row) for row in rows]


def limit_argument(text: str) -> int:
    if not text.isdecimal() or not 1 <= int(text) <= MAX_LIMIT:
        raise argparse.ArgumentTypeError(f"must be from 1 to {MAX_LIMIT}")
    return int(text)


def main() -> None:
    parser = argparse.ArgumentParser(prog="omarchy-qobuz history", description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("add").add_argument("play", nargs="?", help="the play as a JSON object")
    listing = commands.add_parser("list")
    listing.add_argument("--limit", type=limit_argument, default=20)
    listing.add_argument("--json", action="store_true")
    selection = listing.add_mutually_exclusive_group()
    selection.add_argument("--skips", action="store_true", help="list early skips instead of plays")
    selection.add_argument("--imported", action="store_true", help="list tracks from the one-time ZBQ snapshot")
    commands.add_parser("path")
    arguments = parser.parse_args()

    if arguments.command == "add":
        add(arguments.play if arguments.play is not None else os.environ.get("OMARCHY_QOBUZ_PLAY", ""))
    elif arguments.command == "path":
        print(database_path())
    else:
        rows = recent(arguments.limit, arguments.skips, arguments.imported)
        if arguments.json:
            json.dump(rows, sys.stdout, ensure_ascii=False)
            print()
        else:
            for play in rows:
                prefix = "ZBQ" if arguments.imported else datetime.fromtimestamp(play["started_at"]).strftime("%Y-%m-%d %H:%M")
                print(f"{prefix}  {play['artist']} — {play['title']}")


if __name__ == "__main__":
    main()
