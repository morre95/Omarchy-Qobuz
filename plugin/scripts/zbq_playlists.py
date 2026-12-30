"""Read active ZBQ playlist headers and optional, local Qobuz artwork."""

import json
import os
import re
import sqlite3
from contextlib import closing, contextmanager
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


@contextmanager
def readonly(path):
    if path.is_symlink() or not path.is_file():
        raise FileNotFoundError(path)
    with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True, timeout=1)) as db:
        db.execute("PRAGMA query_only=ON")
        db.execute("PRAGMA trusted_schema=OFF")
        yield db


def image_uri(path):
    # Neither a URL from SQLite nor a user-supplied filename goes to QML.
    try:
        if path.is_symlink() or not path.is_file() or path.stat().st_size > 8 * 1024 * 1024:
            return None
        with path.open("rb") as image:
            header = image.read(12)
        if header.startswith((b"\xff\xd8\xff", b"\x89PNG\r\n\x1a\n")) or (
                header[:4] == b"RIFF" and header[8:] == b"WEBP"):
            return path.as_uri()
    except (OSError, ValueError):
        pass
    return None


def cover_urls(artwork, covers, own):
    def valid(url):
        return isinstance(url, str) and url.startswith((
            "https://static.qobuz.com/images/covers/",
            "https://static.qobuz.com/images/playlists/",
            "https://d16tqhufkg1ly0.cloudfront.net/images/playlist/",
        ))

    single = [artwork] if valid(artwork) else []
    if own and single:
        return single
    try:
        tiles = json.loads(covers) if isinstance(covers, str) else []
    except (ValueError, RecursionError):
        tiles = []
    if isinstance(tiles, list):
        return list(dict.fromkeys(url for url in tiles[:4] if valid(url))) or single
    return single


def select_in(db, query, keys):
    # Stay below SQLite's parameter limit even for a large library.
    keys = list(keys)
    for offset in range(0, len(keys), 400):
        batch = keys[offset:offset + 400]
        yield from db.execute(query + "(" + ",".join("?" for _ in batch) + ")", batch)


def zbq_artwork(base, cache, ids):
    images = cache / "zbq/images"
    if images.parent.is_symlink() or images.is_symlink():
        return {}
    # Only the playlist_meta table has the ordered cover list. Never read
    # listening events or infer artwork from adjacent cache entries.
    with readonly(base / "playlist_play_history.db") as db:
        rows = select_in(db, """
            SELECT playlist_id, substr(artwork_url, 1, 1024), substr(covers, 1, 8192), own_image
            FROM playlist_meta WHERE source = 'qobuz' AND playlist_id IN """, ids)
        groups = {str(key): cover_urls(art, covers, own) for key, art, covers, own in rows}

    urls = {url for group in groups.values() for url in group}
    files = {}
    with readonly(images / "image_cache.db") as db:
        for url, key in select_in(db, "SELECT url, hash FROM cached_images WHERE url IN ", urls):
            if isinstance(key, str) and re.fullmatch(r"[a-f0-9]{32}", key):
                files[url] = image_uri(images / (key + ".img"))
    return {key: [files[url] for url in group if files.get(url)] for key, group in groups.items()}


def add_artwork(lists, base, cache):
    try:
        current = zbq_artwork(base, cache, [item["id"] for item in lists])
    except (OSError, sqlite3.Error, ValueError):
        current = {}  # Optional caches may be absent, busy or from another ZBQ version.
    saved = cache / "omarchy-qobuz/playlist-covers"
    have_saved = not saved.parent.is_symlink() and not saved.is_symlink() and saved.is_dir()
    for item in lists:
        key = item["id"]
        covers = current.get(key)
        folder = saved / key
        if not covers and have_saved and not folder.is_symlink() and folder.is_dir():
            covers = [uri for n in range(1, 5) if (uri := image_uri(folder / f"{n}.jpg"))]
        if covers:
            item["covers"] = covers


def playlists(base, cache=None):
    database = snapshot_path(base)
    if not database:
        return []
    # The snapshot is maintained by ZBQ. No writes, account tokens, stream
    # URLs, track data or calls to the Qobuz service are needed here.
    with readonly(database) as db:
        rows = db.execute("""
            SELECT qobuz_playlist_id, substr(name, 1, 256), track_count, is_owned
            FROM qobuz_playlist_snapshot
            WHERE inactive = 0 AND typeof(qobuz_playlist_id) = 'integer'
              AND qobuz_playlist_id > 0 AND typeof(name) = 'text' AND trim(name) <> ''
            ORDER BY is_owned DESC, name COLLATE NOCASE LIMIT 5000
        """)
        lists = [dict(id=str(key), title=title, count=count if isinstance(count, int) else None,
                      owned=bool(owned)) for key, title, count, owned in rows]
    if lists and cache is not None:
        add_artwork(lists, base, cache)
    return lists


if __name__ == "__main__":
    data = os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share"
    cache = os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache"
    try:
        result = playlists(Path(data) / "zbq", Path(cache))
    except (OSError, sqlite3.Error, ValueError):
        result = []
    print(json.dumps(result))
