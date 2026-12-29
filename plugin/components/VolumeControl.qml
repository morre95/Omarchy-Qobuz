import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "../lib/Audio.js" as Audio

Item {
  id: root

  required property var bar
  required property var strings
  required property var audio
  property int maximum: 100
  property int step: 5

  implicitHeight: Math.max(muteButton.implicitHeight, slider.implicitHeight)
  enabled: audio.hasVolume
  opacity: enabled ? 1 : 0.4

  PanelActionButton {
    id: muteButton
    anchors.left: parent.left
    anchors.verticalCenter: parent.verticalCenter
    iconText: Audio.volumeGlyph(root.audio.volume, root.audio.muted)
    fontSize: Style.font.iconLarge
    tooltipText: root.strings.t(root.audio.muted ? "unmute" : "mute")
    foreground: root.bar.foreground
    fontFamily: root.bar.fontFamily
    onClicked: root.audio.toggleMute()
  }

  PanelSlider {
    id: slider
    bar: root.bar
    anchors.left: muteButton.right
    anchors.right: percent.left
    anchors.leftMargin: Style.space(6)
    anchors.rightMargin: Style.space(6)
    anchors.verticalCenter: parent.verticalCenter
    maximum: root.maximum
    step: root.step
    integer: true
    value: root.audio.volume
    opacity: root.audio.muted ? 0.5 : 1
    onMoved: function(value) { root.audio.setVolume(value) }
    onRightClicked: root.audio.toggleMute()
  }

  Label {
    id: percent
    bar: root.bar
    anchors.right: parent.right
    anchors.verticalCenter: parent.verticalCenter
    width: Style.space(38)
    horizontalAlignment: Text.AlignRight
    text: Commons.I18n.formatNumber(slider.dragging ? slider.liveValue : root.audio.volume) + "%"
    opacity: 0.7
    font.pixelSize: Style.font.caption
    font.bold: true
  }
}
