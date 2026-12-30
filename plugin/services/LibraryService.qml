import QtQuick
import Quickshell
import Quickshell.Io
import "../lib/Player.js" as Player
import "../lib/Library.js" as Library

// One connection shared by all monitors. MPRIS remains the only source of
// transport state. Queue positions always come from the playback worker.
Item {
  id: root

  required property var music
  readonly property bool nativePlayer: Player.isNative(music.configuredPlayer)
  readonly property bool available: nativePlayer && client.connected && (browse || index.tracks.length > 0)
  property bool browse: false
  property bool scanning: false
  property int skipped: 0
  property var index: Library.catalog([])
  property var ids: []
  property int current: -1
  property var sound: null
  property var cast: null
  property bool analyzing: false
  property var gainDb: null

  function changeSound(toggleGapless) {
    if (!sound) return
    var next = { off: "track", track: "album", album: "off" }
    send({ op: "sound", gapless: toggleGapless ? !sound.gapless : sound.gapless,
      normalization: toggleGapless ? sound.normalization : next[sound.normalization] })
  }
  property int revision: -1
  readonly property var queue: Library.queue(index, ids)
  readonly property bool failed: errorTimer.running

  readonly property bool showPlaylists: nativePlayer && music.config.player.zbqPlaylists
  readonly property bool loadingPlaylists: headers.running
  property var playlists: []
  readonly property bool canMix: showPlaylists && Player.launchesLibrary(music.config.player.command)
  readonly property bool useHistory: music.config.automations.listeningHistory
  readonly property bool personalized: useHistory && mixes.length > 0 && !!mixes[0].personalized
  readonly property bool loadingMixes: generator.running
  property bool mixFailed: false
  property var mixes: []

  onShowPlaylistsChanged: if (!showPlaylists) playlists = []
  onCanMixChanged: if (!canMix) mixes = []
  onUseHistoryChanged: mixes = []

  function readMixes() {
    if (!canMix || generator.running) return
    mixes = []
    mixFailed = false
    generator.withHistory = useHistory
    generator.running = true
  }

  // Reading membership is a separate, explicit action. Opening the panel
  // alone still reads only playlist headers and cached artwork.
  Process {
    id: generator
    property bool withHistory: false
    command: ["python3", "-B", String(Qt.resolvedUrl("../scripts/daily_mixes.py")).replace(/^file:\/\//, ""),
      root.music.config.player.command[0]].concat(withHistory ? ["--history"] : [])
    stdout: StdioCollector {
      onStreamFinished: {
        if (!root.canMix || generator.withHistory !== root.useHistory) return
        try {
          root.mixes = Library.mixRows(JSON.parse(text), Player.cleanText)
        } catch (e) {
          root.mixFailed = true
        }
      }
    }
  }

  function readPlaylists() {
    if (showPlaylists && !headers.running) headers.running = true
  }

  function openPlaylist(id) {
    var url = Player.playlistUrl(id)
    if (!showPlaylists || !url) return
    // ZBQ routes its launcher URL to the existing instance if one is open.
    Quickshell.execDetached(["uwsm-app", "--", "zbq", url])
  }

  Process {
    id: headers
    command: ["python3", String(Qt.resolvedUrl("../scripts/zbq_playlists.py")).replace(/^file:\/\//, "")]
    stdout: StdioCollector {
      onStreamFinished: {
        if (!root.showPlaylists) return
        try {
          root.playlists = JSON.parse(text).map(function(list) {
            list.title = Player.cleanText(list.title)
            list.search = Library.fold(list.title)
            return list
          })
        } catch (e) {
          root.playlists = []
        }
      }
    }
  }

  function receive(data) {
    try {
      var msg = JSON.parse(data)
      if (msg.error) errorTimer.restart()
      else if (msg.items) {
        cast = msg.cast || null
        sound = msg.sound || null
        analyzing = !!msg.analyzing
        gainDb = msg.gain_db === undefined ? null : msg.gain_db
        current = msg.current === null ? -1 : msg.current
        if (revision !== msg.rev) {
          revision = msg.rev
          ids = msg.items
        }
      } else {
        browse = !!msg.browse
        scanning = !!msg.scanning
        if (msg.songs) {
          index = Library.catalog(msg.songs)
          skipped = msg.skipped
        }
      }
    } catch (e) {
      errorTimer.restart()
    }
  }

  function send(action) {
    if (!available) return
    errorTimer.stop()
    action.rev = revision
    client.write(JSON.stringify(action) + "\n")
    client.flush()
  }

  function enqueue(tracks, start) {
    if (tracks.length) send({ op: start === undefined ? "append" : "replace",
      ids: tracks.map(function(song) { return song.id }), start: start })
  }

  Timer { id: errorTimer; interval: 4000 }

  Socket {
    id: client
    path: Quickshell.env("XDG_RUNTIME_DIR") + "/omarchy-qobuz-player.sock"
    connected: root.nativePlayer
    parser: SplitParser { onRead: data => root.receive(data) }
    onConnectedChanged: {
      if (connected) return
      root.cast = null
      root.sound = null
      root.gainDb = null
      root.analyzing = false
      root.browse = false
      root.index = Library.catalog([])
      root.ids = []
      root.revision = -1
      root.current = -1
      root.skipped = 0
      root.scanning = false
    }
  }
}
