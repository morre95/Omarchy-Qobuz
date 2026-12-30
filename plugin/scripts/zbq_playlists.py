"""Read playlist headers from the current local ZBQ snapshot on request."""

import json
import os
import re
import sqlite3
from contextlib import closing
from pathlib import Path


def snapshot_path(base):
    profile = (base / "last_user_id").read_text(encoding="ascii").strip()
    if not re.fullmatch(r"[0-9]{1,20}", profile):
        return None
    folder = base / "users" / profile
    database = folder / "library.db"
    if database.is_symlink() or folder.is_symlink() or not database.is_file():
        return None
    return database


def playlists(base):
    database = snapshot_path(base)
    if not database:
        return []
    # The snapshot is maintained by ZBQ. No writes, account tokens, stream
    # URLs, track data or calls to the Qobuz service are needed here.
    with closing(sqlite3.connect(database.as_uri() + "?mode=ro", uri=True, timeout=1)) as db:
        rows = db.execute("""
            SELECT qobuz_playlist_id, substr(name, 1, 256), track_count, is_owned
            FROM qobuz_playlist_snapshot
            WHERE inactive = 0 AND typeof(qobuz_playlist_id) = 'integer'
              AND qobuz_playlist_id > 0 AND typeof(name) = 'text' AND trim(name) <> ''
            ORDER BY is_owned DESC, name COLLATE NOCASE LIMIT 5000
        """)
        return [dict(id=str(key), title=title, count=count if isinstance(count, int) else None,
                     owned=bool(owned)) for key, title, count, owned in rows]


if __name__ == "__main__":
    data = os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share"
    try:
        result = playlists(Path(data) / "zbq")
    except (OSError, sqlite3.Error, ValueError):
        result = []
    print(json.dumps(result))
