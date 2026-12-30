"""Generate a read-only Qobuz mix preview when explicitly requested."""

from contextlib import closing
from datetime import date, datetime, time, timedelta
import json
import os
import re
from pathlib import Path
import sqlite3
import subprocess
import sys

from zbq_playlists import snapshot_path
from history import database_path, imported_tracks


TRACK = re.compile(r"https://(?:open\.|play\.|www\.)?qobuz\.com/track/([1-9][0-9]{0,18})/?(?:[?#].*)?")


def snapshot(base):
    database = snapshot_path(base)
    if not database:
        return {}, {}
    titles = {}
    positions = {}
    with closing(sqlite3.connect(database.as_uri() + "?mode=ro", uri=True, timeout=1)) as db:
        rows = db.execute("""
            SELECT qobuz_playlist_id, substr(p.name, 1, 256), t.track_id, t.position
            FROM qobuz_playlist_snapshot AS p
            JOIN qobuz_playlist_snapshot_tracks AS t USING(qobuz_playlist_id)
            WHERE p.inactive = 0 AND typeof(p.name) = 'text' AND trim(p.name) <> ''
              AND typeof(p.qobuz_playlist_id) = 'integer' AND p.qobuz_playlist_id > 0
              AND typeof(t.track_id) = 'integer' AND t.track_id > 0
              AND typeof(t.position) = 'integer' AND t.position >= 0
            LIMIT 100001
        """)
        for index, (key, title, track, position) in enumerate(rows):
            if index >= 100000:
                raise ValueError("too many entries")
            titles[key] = title
            tracks = positions.setdefault(key, {})
            tracks[track] = min(position + 1, tracks.get(track, position + 1))
    return titles, positions


def feedback(path, day, ids):
    """Only match unambiguous Qobuz IDs. A history read must never migrate the DB."""
    events, known = [], {}
    if not path.is_file() or path.is_symlink():
        return events, known
    today = date.fromisoformat(day)
    start = datetime.combine(today - timedelta(days=89), time.min).timestamp()
    end = datetime.combine(today + timedelta(days=1), time.min).timestamp()
    with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True, timeout=1)) as db:
        version = db.execute("PRAGMA user_version").fetchone()[0]
        if version not in (1, 2):
            return events, known
        flag = "skipped" if version == 2 else "0"
        rows = db.execute(f"""
            SELECT track_url, started_at, duration_ms, played_ms, {flag},
                   substr(title, 1, 256), substr(artist, 1, 256)
            FROM plays WHERE started_at >= ? AND started_at < ? AND track_url != ''
            ORDER BY started_at DESC, id DESC LIMIT 20000
        """, (start, end))
        for url, started, duration, played, skipped, title, artist in rows:
            match = TRACK.fullmatch(url)
            if not match or (key := int(match[1])) not in ids:
                continue
            age = (today - date.fromtimestamp(started)).days
            kind = "skip" if skipped else "complete" if duration and played * 5 >= duration * 4 else "play"
            events.append(dict(id=key, age=age, kind=kind))
            counts = known.setdefault(key, dict(trackTitle=title, artist=artist, plays=0, skips=0))
            counts["skips" if skipped else "plays"] += 1
        # A local observation (even a skip) supersedes a recent-list hint.
        # Leave play and skip counts unset when only the snapshot is known.
        for item in imported_tracks(db):
            if len(events) >= 20000:
                break
            key = int(item["track_id"])
            if key not in ids or key in known or not start <= item["observed_at"] < end:
                continue
            age = (today - date.fromtimestamp(item["observed_at"])).days
            events.append(dict(id=key, age=age, kind="recent"))
            known[key] = dict(trackTitle=item["title"], artist=item["artist"])
    return events, known


def generate(base, player, day, use_history=False):
    titles, positions = snapshot(base)
    if not positions:
        return []
    # Keep names and positions out of the ranking input. Pass IDs through
    # stdin, never through the shell or a file shared between profiles.
    request = dict(day=day, playlists={key: list(tracks) for key, tracks in positions.items()})
    known = {}
    if use_history:
        ids = {track for tracks in positions.values() for track in tracks}
        try:
            request["history"], known = feedback(database_path(), day, ids)
        except (sqlite3.Error, OSError, TypeError, ValueError, OverflowError):
            # An unreadable history must not prevent a playlist-only preview.
            pass
    result = subprocess.run([player, "--daily-mixes"], input=json.dumps(request, separators=(",", ":")),
                            text=True, capture_output=True, timeout=10, check=True)
    previews = []
    for mix in json.loads(result.stdout):
        seed = mix["seed"]
        tracks = []
        for pick in mix["tracks"]:
            track, source = pick["id"], pick["source"]
            tracks.append(dict(known.get(track, {}), id=str(track), title=titles[source], source=str(source),
                               position=positions[source][track], appearances=pick["appearances"]))
        previews.append(dict(id=str(seed), title=titles[seed], tracks=tracks, personalized=bool(known)))
    return previews


if __name__ == "__main__":
    data = os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share"
    try:
        mixes = generate(Path(data) / "zbq", sys.argv[1], date.today().isoformat(), sys.argv[2:] == ["--history"])
    except (OSError, sqlite3.Error, ValueError, subprocess.SubprocessError, LookupError, TypeError):
        sys.exit("Cannot read the playlist snapshot or run the mix generator")
    print(json.dumps(mixes))
