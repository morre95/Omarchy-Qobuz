import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Services.Pipewire
import qs.Commons
import "../lib/Audio.js" as Audio

// The system's audio outputs: which one is in use, its volume, and what it is.
Item {
  id: root

  required property var config

  readonly property var sink: Pipewire.defaultAudioSink
  readonly property var nodes: Pipewire.nodes.values
  readonly property var sinks: nodes.filter(function(node) { return node && node.isSink && !node.isStream })
  readonly property var sinkNames: sinks.map(function(node) { return String(node.name) })

  // An effects chain can be the selected output without being where loudness
  // lives. Omarchy knows how to find the device behind one; a plain ALSA or
  // Bluetooth sink is its own.
  property string volumeSinkName: ""
  readonly property var volumeSink: sinks.find(function(node) { return String(node.name) === root.volumeSinkName }) || sink
  readonly property bool hasVolume: !!volumeSink && !!volumeSink.audio
  readonly property int volume: hasVolume ? Math.round(volumeSink.audio.volume * 100) : 0
  readonly property bool muted: hasVolume && volumeSink.audio.muted

  readonly property var port: PulseAudio.portFor(sink)
  readonly property bool usesHeadphones: Audio.isHeadphones(sink, port)
  readonly property string sinkLabel: sink ? Audio.outputLabel(sink, port) : ""

  // What pactl adds, by sink name. Read when something asks for it, and kept
  // up to date only while a panel shows it.
  property var details: ({})
  property bool watching: false
  readonly property alias readingDetails: sinkDetails.running
  readonly property string rateLabel: sink ? Audio.rateLabel(details[sink.name]) : ""

  signal detailsRead

  // Plain values rather than PipeWire nodes: a node can vanish while a list
  // row still points at it, which crashes the shell.
  readonly property var outputs: {
    var rows = []
    for (var i = 0; i < sinks.length; i++) {
      var node = sinks[i]
      var known = details[node.name]
      var active = node === sink
      if (AudioNodes.platformHides(node.name, sinkNames) || (known && !known.available && !active)) continue
      var nodePort = PulseAudio.portFor(node)
      rows.push({
        id: node.id,
        name: String(node.name),
        label: Audio.outputLabel(node, nodePort),
        glyph: Audio.outputGlyph(node, nodePort, known ? known.connection : ""),
        headphones: Audio.isHeadphones(node, nodePort),
        connection: known ? known.connection : "",
        active: active,
        rate: known && known.running ? known.rate : null,
        format: known && known.running ? known.format : null
      })
    }
    return rows
  }

  function setVolume(percent) {
    if (!hasVolume) return false
    volumeSink.audio.volume = Audio.clampPercent(percent, config.audio.maxVolume) / 100
    if (percent > 0) volumeSink.audio.muted = false
    return true
  }

  function stepVolume(steps) {
    return setVolume(volume + steps * config.audio.volumeStep)
  }

  function toggleMute() {
    if (!hasVolume) return false
    volumeSink.audio.muted = !volumeSink.audio.muted
    return true
  }

  function selectOutput(name) {
    var node = sinks.find(function(candidate) { return String(candidate.name) === name })
    if (!node) return false
    Pipewire.preferredDefaultAudioSink = node
    // Also moves the streams that are already playing.
    Quickshell.execDetached(["omarchy-audio-output-set-default", String(node.id), String(node.name)])
    return true
  }

  function refreshDetails() {
    if (sinkDetails.running) sinkDetails.stale = true
    else sinkDetails.running = true
  }

  function resolveVolumeSink() {
    var name = sink ? String(sink.name) : ""
    if (name === "" || /^(alsa|bluez)_output\./.test(name)) volumeSinkName = name
    else volumeSinkLookup.running = true
  }

  onSinkChanged: resolveVolumeSink()
  onWatchingChanged: if (watching) refreshDetails()
  Component.onCompleted: {
    resolveVolumeSink()
    refreshDetails()
  }

  // Follows every sink event, a device waking up or changing rate included.
  Connections {
    target: PulseAudio
    enabled: root.watching
    function onPortsChanged() { root.refreshDetails() }
  }

  PwObjectTracker { objects: root.sinks }

  Process {
    id: volumeSinkLookup
    command: ["omarchy-audio-output-sink"]
    stdout: StdioCollector { onStreamFinished: root.volumeSinkName = text.trim() }
  }

  Process {
    id: sinkDetails
    property bool stale: false
    command: ["pactl", "--format=json", "list", "sinks"]
    environment: ({ LC_ALL: "C" })
    stdout: StdioCollector { id: sinkList }
    onExited: function(exitCode) {
      if (exitCode === 0) root.details = Audio.parseSinks(sinkList.text)
      else root.config.warn("pactl could not list the audio outputs")
      root.detailsRead()
      if (!stale) return
      stale = false
      Qt.callLater(root.refreshDetails)
    }
  }
}
