import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Services.Mpris
import "../lib/Player.js" as Player

// The Qobuz player, and only that one: its state, its current track, and the
// actions it supports.
Item {
  id: root

  required property var config
  property bool casting: false
  signal nextRequested()
  signal seekRequested()

  readonly property var configuredPlayer: Player.findPlayer(Mpris.players.values, config.player.name)
  readonly property var player: !casting && config.player.zbqPlaylists
    ? Player.playlistTransport(Mpris.players.values, configuredPlayer, MprisPlaybackState.Playing, MprisPlaybackState.Stopped)
    : configuredPlayer
  readonly property bool followingZbq: configuredPlayer !== player

  onPlayerChanged: {
    requestedStatus = ""
    positionCorrection = 0
  }
  readonly property bool running: player !== null
  readonly property string playerName: running ? Player.cleanText(player.identity) : ""
  readonly property string reportedStatus: !running ? "not-running"
    : player.playbackState === MprisPlaybackState.Playing ? "playing"
    : player.playbackState === MprisPlaybackState.Paused ? "paused" : "stopped"

  // What was last asked for, until the player reports it or time is up.
  // ZBQ takes up to 0.7 seconds to report that it paused, and until then a
  // second press would be answered from the state before the first.
  property string requestedStatus: ""
  readonly property string status: requestedStatus || reportedStatus
  readonly property bool playing: status === "playing"

  // A stopped player may keep its last metadata; that is not a current track.
  readonly property var track: {
    if (!player || status === "stopped" || status === "not-running") return null
    var title = Player.cleanText(player.trackTitle)
    var artist = Player.cleanText(player.trackArtist)
    if (!title && !artist) return null
    return {
      title: title,
      artist: artist,
      album: Player.cleanText(player.trackAlbum),
      artUrl: Player.safeArtUrl(player.trackArtUrl),
      url: Player.safeTrackUrl(player.metadata["xesam:url"]),
      duration: player.lengthSupported ? Math.max(0, player.length) : 0
    }
  }
  readonly property string trackKey: Player.trackKey(track)

  readonly property bool canSeek: running && player.canSeek && player.positionSupported
    && !!track && track.duration > 0 && !Player.dropsSeeks(player, track)
  readonly property bool canGoNext: running && player.canGoNext
  readonly property bool canGoPrevious: running && player.canGoPrevious
  readonly property bool canRaise: running && player.canRaise
  readonly property bool canTogglePlaying: running && (playing ? player.canPause : player.canPlay)

  // Whether the configured command can be started. Unknown reads as installed,
  // so nothing claims the player is missing before that has been checked.
  property bool installed: true
  property bool starting: false

  // Quickshell counts on from the last position it was told, and ZBQ tells
  // nobody when streamed music is moved in its own window.
  property real positionCorrection: 0

  function position() {
    if (!player || !player.positionSupported) return 0
    var seconds = Math.max(0, player.position + positionCorrection)
    return track && track.duration > 0 ? Math.min(track.duration, seconds) : seconds
  }

  function checkPosition() {
    if (player && player.positionSupported) positionCheck.running = true
  }

  function busctl(verb, member) {
    return ["busctl", "--user", verb, player.dbusName, "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player", member]
  }

  function play() {
    if (!running || !player.canPlay) return false
    request("Play", "playing")
    return true
  }

  function pause() {
    if (!running || !player.canPause) return false
    request("Pause", "paused")
    return true
  }

  // Not player.play() and player.pause(): those skip the call when the player
  // last reported the wanted state, which may be the one before the last press.
  // A stopped player may have nothing to play, so nothing is promised for it.
  function request(method, wanted) {
    Quickshell.execDetached(busctl("call", method))
    if (reportedStatus === "stopped") return
    requestedStatus = wanted
    requestTimeout.restart()
  }

  function playPause() {
    return playing ? pause() : play()
  }

  function next() {
    if (!canGoNext) return false
    nextRequested()
    player.next()
    return true
  }

  function previous() {
    if (!canGoPrevious) return false
    player.previous()
    return true
  }

  function seekTo(seconds) {
    if (!canSeek) return false
    seekRequested()
    player.position = Math.max(0, Math.min(track.duration, seconds))
    return true
  }

  function seekBy(offset) {
    return seekTo(position() + offset)
  }

  // Brings a running player to the front, or starts it.
  function launch() {
    if (running) {
      if (canRaise) player.raise()
      return
    }
    if (starting) return
    starting = true
    startTimeout.restart()
    installedCheck.launchAfter = true
    checkInstalled()
  }

  function checkInstalled() {
    installedCheck.running = true
  }

  onReportedStatusChanged: {
    if (reportedStatus === requestedStatus || !running) requestedStatus = ""
  }

  Timer {
    id: requestTimeout
    interval: 2000
    onTriggered: root.requestedStatus = ""
  }

  Process {
    id: positionCheck
    command: root.player ? root.busctl("get-property", "Position") : []
    stdout: StdioCollector {
      onStreamFinished: if (root.running) root.positionCorrection = Player.positionCorrection(text, root.player.position)
    }
    stderr: StdioCollector {}
  }

  Connections {
    target: root.player
    function onPositionChanged() { root.positionCorrection = 0 }
  }

  onRunningChanged: {
    if (!running) return
    starting = false
    installed = true
    startTimeout.stop()
  }

  Component.onCompleted: {
    checkInstalled()
    if (config.player.autostart) firstStart.running = true
  }

  Process {
    id: installedCheck
    property bool launchAfter: false
    command: ["sh", "-c", 'command -v -- "$1"', "sh", root.config.player.command[0]]
    onExited: function(exitCode) {
      root.installed = exitCode === 0
      if (!launchAfter) return
      launchAfter = false
      if (root.installed) {
        Quickshell.execDetached(["uwsm-app", "--"].concat(root.config.player.command))
      } else {
        root.starting = false
        root.config.warn("cannot start the player: " + root.config.player.command[0] + " was not found")
      }
    }
  }

  // The player unpacks itself and signs in before it shows up on the bus.
  Timer {
    id: startTimeout
    interval: 60000
    onTriggered: root.starting = false
  }

  // mkdir succeeds once per login, so reloading the plugin or restarting the
  // shell does not bring back a player the user has closed.
  Process {
    id: firstStart
    command: ["mkdir", Quickshell.env("XDG_RUNTIME_DIR") + "/omarchy-qobuz-autostarted"]
    stderr: StdioCollector {}
    onExited: function(exitCode) {
      if (exitCode === 0 && !root.running) root.launch()
    }
  }
}
