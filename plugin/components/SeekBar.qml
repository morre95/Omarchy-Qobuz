import QtQuick
import qs.Commons
import qs.Ui
import "../lib/Player.js" as Player

Column {
  id: root

  required property var bar
  required property var music
  readonly property real duration: music.track ? music.track.duration : 0
  property real position: 0

  function readPosition() {
    position = music.position()
  }

  visible: duration > 0
  spacing: 0

  Component.onCompleted: readPosition()

  // A player does not announce its position as it plays, only when it jumps,
  // so the bar reads it while it is on screen and moving.
  Timer {
    interval: 500
    repeat: true
    running: root.visible && root.music.playing
    onTriggered: root.readPosition()
  }

  Timer {
    interval: 2000
    repeat: true
    triggeredOnStart: true
    running: root.visible
    onTriggered: root.music.checkPosition()
  }

  Connections {
    target: root.music.player
    function onPositionChanged() { root.readPosition() }
  }

  Connections {
    target: root.music
    function onTrackKeyChanged() { root.readPosition() }
    function onPositionCorrectionChanged() { root.readPosition() }
  }

  PanelSlider {
    id: slider
    bar: root.bar
    width: parent.width
    maximum: Math.max(1, root.duration)
    step: 5
    value: root.position
    enabled: root.music.canSeek
    onReleased: function(value) {
      if (root.music.seekTo(value)) root.position = value
    }
  }

  // Without a handle the slider is a plain progress line.
  Binding {
    target: slider
    property: "knobSize"
    value: 0
    when: !root.music.canSeek
  }

  Item {
    width: parent.width
    height: elapsed.implicitHeight

    Label {
      id: elapsed
      bar: root.bar
      anchors.left: parent.left
      text: Player.formatTime(slider.dragging ? slider.liveValue : root.position)
      opacity: 0.7
      font.pixelSize: Style.font.caption
    }

    Label {
      bar: root.bar
      anchors.right: parent.right
      text: Player.formatTime(root.duration)
      opacity: 0.7
      font.pixelSize: Style.font.caption
    }
  }
}
