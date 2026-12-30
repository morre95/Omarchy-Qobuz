import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "../lib/Player.js" as Player

CursorSurface {
  id: root
  required property int index
  required property var modelData
  required property var panel

  readonly property bool inQueue: panel.editing
  readonly property bool inAlbum: !!panel.album
  readonly property bool compact: width < Style.space(445)
  readonly property bool playing: inQueue ? panel.library.current === index : !!panel.playing && panel.playing.id === modelData.id
  readonly property int gap: Style.space(compact ? 5 : 12)
  height: Style.space(54)
  hasCursor: panel.row === index
  current: playing
  foreground: panel.bar.foreground

  component Action: PanelActionButton {
    foreground: root.foreground
    fontFamily: root.panel.bar.fontFamily
    size: Style.space(root.compact ? 25 : 30)
  }

  MouseArea {
    anchors.fill: parent
    hoverEnabled: true
    cursorShape: Qt.PointingHandCursor
    onPositionChanged: root.panel.row = root.index
    onClicked: root.panel.activate(root.index)
  }

  Label {
    id: number
    width: visible ? Style.space(40) : 0
    visible: root.inAlbum || root.inQueue
    bar: root.panel.bar
    anchors.verticalCenter: parent.verticalCenter
    horizontalAlignment: Text.AlignHCenter
    color: root.playing ? Commons.Color.accent : root.foreground
    opacity: root.playing ? 1 : 0.6
    text: root.playing ? "󰓃" : root.inQueue || !root.modelData.number ? root.index + 1
      : (root.modelData.disc > 1 ? root.modelData.disc + "." : "") + root.modelData.number
  }

  RecordCover {
    id: art
    visible: !root.inAlbum && !root.compact
    anchors.left: number.right
    anchors.leftMargin: root.inQueue ? 0 : root.gap
    anchors.verticalCenter: parent.verticalCenter
    width: visible ? Style.space(40) : 0
    artUrl: root.panel.service.config.panel.showAlbumArt ? root.modelData.cover || "" : ""
    albumKey: root.modelData.key || ""
  }

  Column {
    anchors.left: art.right
    anchors.leftMargin: root.gap
    anchors.right: albumName.left
    anchors.rightMargin: root.gap
    anchors.verticalCenter: parent.verticalCenter
    spacing: Style.space(3)
    Label {
      bar: root.panel.bar
      width: parent.width
      text: root.modelData.title || root.panel.strings.t("unavailable")
      font.bold: true
      color: root.playing ? Commons.Color.accent : root.foreground
    }
    Label {
      bar: root.panel.bar
      width: parent.width
      visible: !!text
      text: root.modelData.artist || ""
      opacity: 0.65
      font.pixelSize: Style.font.bodySmall
    }
  }

  Label {
    id: albumName
    bar: root.panel.bar
    visible: !root.inAlbum && root.width >= Style.space(650)
    width: visible ? Math.floor(parent.width * 0.24) : 0
    anchors.right: duration.left
    anchors.verticalCenter: parent.verticalCenter
    text: root.modelData.album || root.modelData.directory || ""
    opacity: 0.74
  }

  Label {
    id: duration
    bar: root.panel.bar
    visible: !root.compact
    width: visible ? Style.space(72) : 0
    horizontalAlignment: Text.AlignRight
    anchors.right: buttons.left
    anchors.rightMargin: root.gap
    anchors.verticalCenter: parent.verticalCenter
    text: root.modelData.seconds ? Player.formatTime(root.modelData.seconds) : "—"
    opacity: 0.72
  }

  Row {
    id: buttons
    anchors.right: parent.right
    anchors.rightMargin: root.gap
    anchors.verticalCenter: parent.verticalCenter
    Action {
      visible: root.inQueue
      enabled: root.index > 0
      iconText: "󰁝"
      tooltipText: root.panel.strings.t("moveUp")
      onClicked: root.panel.move(root.index, -1)
    }
    Action {
      visible: root.inQueue
      enabled: root.index + 1 < root.panel.count
      iconText: "󰁅"
      tooltipText: root.panel.strings.t("moveDown")
      onClicked: root.panel.move(root.index, 1)
    }
    Action {
      iconText: root.inQueue ? "󰅖" : "󰐕"
      tooltipText: root.panel.strings.t(root.inQueue ? "removeSong" : "addSong")
      hoverColor: root.inQueue ? Commons.Color.urgent : root.foreground
      onClicked: root.inQueue ? root.panel.remove(root.index) : root.panel.append(root.index)
    }
  }
}
