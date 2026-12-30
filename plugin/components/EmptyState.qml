import QtQuick
import qs.Commons
import qs.Ui

// What the panel shows instead of a track, and the way out of it.
Column {
  id: root

  required property var bar
  required property var strings
  required property var music
  required property string command

  readonly property string situation: music.running ? "idle"
    : music.starting ? "starting"
    : music.installed ? "stopped" : "missing"

  topPadding: Style.space(24)
  bottomPadding: Style.space(24)
  spacing: Style.space(10)

  Label {
    bar: root.bar
    anchors.horizontalCenter: parent.horizontalCenter
    text: "󰝚"
    font.pixelSize: Style.font.displayLarge * 2
    opacity: 0.35
  }

  Label {
    bar: root.bar
    width: parent.width
    horizontalAlignment: Text.AlignHCenter
    text: root.strings.t({ idle: "nothingPlaying", starting: "starting", stopped: "notRunning", missing: "notInstalled" }[root.situation])
    font.pixelSize: Style.font.title
    font.bold: true
  }

  Label {
    bar: root.bar
    width: parent.width
    visible: text !== ""
    horizontalAlignment: Text.AlignHCenter
    wrapMode: Text.Wrap
    text: root.situation === "idle" && root.music.canRaise ? root.strings.t("pickSomething").arg(root.music.playerName)
      : root.situation === "missing" ? root.strings.t("notInstalledHint").arg(root.command) : ""
    opacity: 0.7
    font.pixelSize: Style.font.bodySmall
  }

  Button {
    anchors.horizontalCenter: parent.horizontalCenter
    visible: root.situation === "stopped" || root.situation === "idle" && (root.music.canRaise || root.music.canTogglePlaying)
    text: root.strings.t(root.situation !== "idle" ? "start" : root.music.canRaise ? "openPlayer" : "play")
    bordered: true
    foreground: root.bar.foreground
    fontFamily: root.bar.fontFamily
    onClicked: {
      if (root.situation === "idle" && !root.music.canRaise) root.music.play()
      else root.music.launch()
    }
  }
}
