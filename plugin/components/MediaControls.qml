import QtQuick
import qs.Commons
import qs.Ui

// Previous, play or pause, next. In that order in every language: the glyphs
// point along the track, not along the text.
Row {
  id: root

  required property var bar
  required property var strings
  required property var music

  LayoutMirroring.enabled: false
  LayoutMirroring.childrenInherit: true
  spacing: Style.space(10)

  component TransportButton: Button {
    anchors.verticalCenter: parent.verticalCenter
    foreground: root.bar.foreground
    fontFamily: root.bar.fontFamily
    iconSize: Style.font.iconLarge
    opacity: enabled ? 1 : 0.4
  }

  TransportButton {
    iconText: "󰒮"
    tooltipText: root.strings.t("previous")
    enabled: root.music.canGoPrevious
    onClicked: root.music.previous()
  }

  TransportButton {
    iconText: root.music.playing ? "󰏤" : "󰐊"
    tooltipText: root.strings.t(root.music.playing ? "pause" : "play")
    bordered: true
    iconSize: Style.font.displayLarge
    horizontalPadding: Style.space(18)
    enabled: root.music.canTogglePlaying
    onClicked: root.music.playPause()
  }

  TransportButton {
    iconText: "󰒭"
    tooltipText: root.strings.t("next")
    enabled: root.music.canGoNext
    onClicked: root.music.next()
  }
}
