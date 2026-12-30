// Finds the Qobuz player among the running MPRIS players, and turns its
// metadata into text that is safe to show. Plain functions, so the unit tests
// load this file in Node.

var BUS_PREFIX = "org.mpris.MediaPlayer2."
var NATIVE_BUS = "OmarchyQobuz"
var ZBQ_BUS = "lol.zbq.ZBQ"

// The players "auto" recognizes, in order of preference, by the exact name
// each one takes on the session bus. Nothing here matches on a substring: a
// browser or another music app must never be taken for the Qobuz player.
//
// Keep ZBQ first for existing installations. The optional native player can
// also be selected explicitly when both are running.
var KNOWN_PLAYERS = [
  { label: "ZBQ", bus: ZBQ_BUS },
  { label: "Omarchy Qobuz Player", bus: NATIVE_BUS },
  { label: "QBZ", bus: "com.blitzfc.qbz" },
  { label: "QBZ", bus: "qbz" }
]

function busSuffix(player) {
  var name = String(player && player.dbusName || "")
  return name.indexOf(BUS_PREFIX) === 0 ? name.slice(BUS_PREFIX.length) : name
}

// A second copy of an app registers as <name>.instance<something>.
function hasBusName(player, name) {
  var suffix = busSuffix(player)
  return suffix === name || suffix.indexOf(name + ".instance") === 0
}

function isNative(player) {
  return busSuffix(player) === NATIVE_BUS
}

// Both apps may be present. Keep the native library connected even when
// transport controls follow a playlist playing in ZBQ.
function playlistTransport(players, native, playing, stopped) {
  if (!isNative(native) || native.playbackState === playing) return native
  var zbq = players.find(function(p) { return hasBusName(p, ZBQ_BUS) })
  if (zbq && (zbq.playbackState === playing || native.playbackState === stopped && zbq.playbackState !== stopped)) return zbq
  return native
}

function playlistUrl(id) {
  return /^[1-9][0-9]{0,18}$/.test(String(id)) ? "https://open.qobuz.com/playlist/" + id : ""
}

function launchesLibrary(command) {
  return /(^|\/)omarchy-qobuz-player$/.test(command[0]) && command[1] === "--library"
}

function matchesName(player, name) {
  var wanted = name.toLowerCase()
  return hasBusName(player, name)
    || String(player.identity || "").toLowerCase() === wanted
    || String(player.desktopEntry || "").toLowerCase() === wanted
}

function findPlayer(players, name) {
  var list = players || []
  var i
  if (name !== "auto") {
    for (i = 0; i < list.length; i++)
      if (list[i] && matchesName(list[i], name)) return list[i]
    return null
  }
  for (var k = 0; k < KNOWN_PLAYERS.length; k++)
    for (i = 0; i < list.length; i++)
      if (list[i] && hasBusName(list[i], KNOWN_PLAYERS[k].bus)) return list[i]
  return null
}

// Metadata comes from outside. Control characters and line breaks would break
// a one-line label, and bidirectional overrides could reorder what follows.
function cleanText(value) {
  return String(value === undefined || value === null ? "" : value)
    .replace(/[\u0000-\u001f\u007f-\u009f\u2028\u2029]+/g, " ")
    .replace(/[\u202a-\u202e\u2066-\u2069]/g, "")
    .replace(/ {2,}/g, " ")
    .trim()
}

// Counts characters rather than UTF-16 units, so an emoji is never cut in half.
function clip(text, maxLength) {
  var characters = Array.from(text)
  if (characters.length <= maxLength) return text
  return characters.slice(0, Math.max(1, maxLength - 1)).join("").replace(/\s+$/, "") + "…"
}

function barLabel(track, options) {
  var parts = []
  if (options.showArtist && track.artist) parts.push(track.artist)
  if (options.showTitle && track.title) parts.push(track.title)
  return clip(parts.join(" — "), options.maxLength)
}

function formatTime(seconds) {
  var total = Math.max(0, Math.floor(Number(seconds) || 0))
  var hours = Math.floor(total / 3600)
  var minutes = Math.floor(total / 60) % 60
  var rest = String(total % 60).padStart(2, "0")
  return hours > 0 ? hours + ":" + String(minutes).padStart(2, "0") + ":" + rest : minutes + ":" + rest
}

// Only covers from the player's own files or over HTTPS are loaded.
function safeArtUrl(url) {
  var text = String(url || "")
  return /^file:\/\/\/[^\u0000-\u0020]+$/.test(text) || /^https:\/\/[^\s\/]+\/\S*$/.test(text) ? text : ""
}

function safeTrackUrl(url) {
  var text = String(url || "")
  return /^https:\/\/([a-z0-9-]+\.)*qobuz\.com\/\S*$/.test(text) ? text : ""
}

// Tells tracks apart. mpris:trackid is no use for that: ZBQ hands out a new
// one every time it republishes a track, for instance once its cover arrives.
function trackKey(track) {
  if (!track || !track.title && !track.artist) return ""
  return JSON.stringify([track.url || "", track.title, track.artist, track.album, Math.round(track.duration || 0)])
}

// ZBQ accepts a seek in streamed music and then drops it: it works out where to
// go from the length its engine for local files knows, which is zero for a
// stream. Only streamed tracks have a link.
function dropsSeeks(player, track) {
  return hasBusName(player, ZBQ_BUS) && !!track.url
}

// How many seconds the shown position is off, given what busctl printed for the
// player's own. ZBQ rounds to whole seconds and updates once a second, so a
// difference below two seconds is no jump.
function positionCorrection(output, shown) {
  var match = /^x (\d+)\s*$/.exec(output)
  if (!match) return 0
  var difference = Number(match[1]) / 1000000 - shown
  return Math.abs(difference) < 2 ? 0 : difference
}

// "90", "1:30" and "1:02:03" are positions; "+10" and "-10" are offsets.
// Returns { offset } or { position } in seconds, or null.
function parseSeek(text) {
  var value = String(text || "")
  var offset = /^([+-])(\d{1,6})$/.exec(value)
  if (offset) return { offset: Number(offset[2]) * (offset[1] === "-" ? -1 : 1) }
  if (/^\d{1,6}$/.test(value)) return { position: Number(value) }
  var clock = /^(?:(\d{1,3}):)?(\d{1,2}):([0-5]\d)$/.exec(value)
  if (clock) return { position: Number(clock[1] || 0) * 3600 + Number(clock[2]) * 60 + Number(clock[3]) }
  return null
}

if (typeof module !== "undefined") {
  module.exports = {
    KNOWN_PLAYERS: KNOWN_PLAYERS,
    findPlayer: findPlayer,
    isNative: isNative,
    playlistTransport: playlistTransport,
    playlistUrl: playlistUrl,
    launchesLibrary: launchesLibrary,
    cleanText: cleanText,
    clip: clip,
    barLabel: barLabel,
    formatTime: formatTime,
    safeArtUrl: safeArtUrl,
    safeTrackUrl: safeTrackUrl,
    trackKey: trackKey,
    dropsSeeks: dropsSeeks,
    positionCorrection: positionCorrection,
    parseSeek: parseSeek
  }
}
