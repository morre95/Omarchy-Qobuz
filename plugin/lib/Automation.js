// The decisions behind the automations, apart from the shell objects they act
// on. Plain functions, so the unit tests load this file in Node.

// ------------------------------------------------------- listening sessions
//
// A session is one track being listened to. It gathers the time the track
// spent playing, which is not the time since it started: pauses don't count.

function emptySession() {
  return { key: "", track: null, startedAt: 0, playedMs: 0, playingSince: 0 }
}

// Moves the session on to what the player is doing at `now`. Returns the new
// session, and in `finished` the one it replaced if the track changed.
function advanceSession(session, key, track, playing, now) {
  var played = session.playedMs + (session.playingSince > 0 ? Math.max(0, now - session.playingSince) : 0)
  var playingSince = playing && key !== "" ? now : 0

  if (key === session.key) {
    return {
      session: { key: key, track: track || session.track, startedAt: playingSince && !played && !session.playingSince ? now : session.startedAt, playedMs: played, playingSince: playingSince },
      finished: null
    }
  }
  return {
    session: { key: key, track: track, startedAt: now, playedMs: 0, playingSince: playingSince },
    finished: session.key === "" ? null
      : { key: session.key, track: session.track, startedAt: session.startedAt, playedMs: cappedPlayed(session.track, played), playingSince: 0 }
  }
}

// A machine that slept through a track would otherwise claim hours of it.
function cappedPlayed(track, playedMs) {
  var durationMs = Math.round((track && track.duration || 0) * 1000)
  return Math.round(durationMs > 0 ? Math.min(playedMs, durationMs) : playedMs)
}

// Skipping through an album is not listening to it: half a minute counts, or
// half of a track shorter than a minute.
function wasListenedTo(session) {
  if (!session || !session.track) return false
  var durationMs = (session.track.duration || 0) * 1000
  var needed = durationMs > 0 ? Math.min(30000, durationMs / 2) : 30000
  return session.playedMs >= needed
}

// MPRIS does not identify the cause of a track change. Require a transition
// between two playing tracks on the same player, observed from the start.
// Ignore brief metadata churn unless the listener actually pressed Next.
function listeningEvent(previous, step, interrupted, nextAt, now) {
  var done = step.finished
  if (!done || !done.track) return null
  var track = done.track
  var skipped = !wasListenedTo(done)
  var confirmed = nextAt >= done.startedAt && now >= nextAt && now - nextAt <= 3000
  if (skipped && (interrupted || !previous.playingSince || !step.session.playingSince
      || !(track.duration > 0) || (!confirmed && done.playedMs < 1500))) return null
  return {
    started_at: Math.floor(done.startedAt / 1000),
    artist: track.artist,
    title: track.title,
    album: track.album,
    duration_ms: Math.round(track.duration * 1000),
    played_ms: done.playedMs,
    track_url: (track.url || "").split(/[?#]/)[0],
    skipped: skipped
  }
}

// --------------------------------------------------------- locking the screen

// Remembers what was paused, so that unlocking resumes that and nothing else.
function pausedByLock(playerName, key) {
  return { playerName: playerName, key: key }
}

function shouldResume(paused, playerName, key, isPlaying) {
  return !!paused && !isPlaying && key !== "" && paused.playerName === playerName && paused.key === key
}

// ------------------------------------------------------ losing the headphones

// Whether the headphones that were in use are gone, as opposed to the user, or
// a newly connected device, having moved the sound elsewhere while they stay
// connected. `details` comes from Audio.parseSinks and may lack the sink.
function headphonesGone(previous, sinkNames, details) {
  if (!previous || !previous.headphones) return false
  if (sinkNames.indexOf(previous.name) === -1) return true
  var sink = details[previous.name]
  return !!sink && !sink.available
}

// -------------------------------------------------------------------- hooks

// Hooks get their data as environment variables, never as part of a command
// line, so a track title cannot be run as code by the shell that starts them.
function hookEnvironment(event, context) {
  var environment = { OMARCHY_QOBUZ_EVENT: event }
  for (var key in context) {
    var value = context[key]
    environment["OMARCHY_QOBUZ_" + key.toUpperCase()] =
      String(value === undefined || value === null ? "" : value).replace(/\u0000/g, "")
  }
  return environment
}

// Notification bodies may carry markup; a track title must not.
function escapeMarkup(text) {
  return String(text).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
}

if (typeof module !== "undefined") {
  module.exports = {
    emptySession: emptySession,
    advanceSession: advanceSession,
    wasListenedTo: wasListenedTo,
    listeningEvent: listeningEvent,
    pausedByLock: pausedByLock,
    shouldResume: shouldResume,
    headphonesGone: headphonesGone,
    hookEnvironment: hookEnvironment,
    escapeMarkup: escapeMarkup
  }
}
