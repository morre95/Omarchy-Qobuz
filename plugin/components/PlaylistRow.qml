import QtQuick
import qs.Commons
import qs.Ui
import "../lib/Library.js" as Library

// A local ZBQ playlist header is a link. It has no playable file or queue ID.
CursorSurface {
  id: root
  required property int index
  required property var modelData
  required property var panel

  readonly property int gap: Style.space(12)
  readonly property bool preview: !!modelData.tracks
  readonly property bool pick: !!modelData.source
  readonly property string sourcePosition: pick ? panel.strings.t("sourcePosition").arg(modelData.position).arg(modelData.title) : ""
  readonly property string actionText: panel.strings.t(preview ? "viewMix" : pick ? "openSource" : "openPlaylist")
  height: Style.space(60)
  hasCursor: panel.row === index
  foreground: panel.bar.foreground

  Item {
    id: art
    width: Style.space(44)
    height: width
    anchors.left: parent.left
    anchors.leftMargin: root.gap
    anchors.verticalCenter: parent.verticalCenter
    readonly property bool playlist: !root.preview && !root.pick
    readonly property var covers: playlist && root.panel.service.config.panel.showAlbumArt
      ? root.modelData.covers || [] : []

    RecordCover {
      anchors.fill: parent
      visible: !art.playlist
      artUrl: ""
      albumKey: root.modelData.id
    }

    Label {
      anchors.centerIn: parent
      visible: art.playlist && !art.covers.length
      bar: root.panel.bar
      font.pixelSize: Style.font.iconLarge
      text: "󰲹"
    }

    Repeater {
      model: art.covers
      delegate: SizedImage {
        required property int index
        required property string modelData
        readonly property var tile: Library.coverTile(art.width, art.covers.length, index)
        x: tile.x
        y: tile.y
        width: tile.width
        height: tile.height
        crop: true
        url: art.visible && modelData.startsWith("file:///") ? modelData : ""
      }
    }
  }

  Column {
    anchors.left: art.right
    anchors.leftMargin: root.gap
    anchors.right: action.left
    anchors.rightMargin: root.gap
    anchors.verticalCenter: parent.verticalCenter
    spacing: Style.space(3)
    Label {
      bar: root.panel.bar
      width: parent.width
      text: {
        if (root.preview) return root.panel.strings.t("mixNumber").arg(root.modelData.rank) + "   ·   " + root.modelData.title
        if (root.pick) {
          var label = [root.modelData.trackTitle, root.modelData.artist].filter(Boolean).join("  ·  ")
          return root.modelData.rank + ".   " + (label || root.sourcePosition)
        }
        return root.modelData.title
      }
      font.bold: true
      font.pixelSize: Style.font.subtitle
    }
    Label {
      bar: root.panel.bar
      width: parent.width
      text: {
        if (root.preview) {
          var related = root.modelData.tracks.filter(t => t.source !== root.modelData.id).length
          return root.panel.strings.t("trackCount").arg(root.modelData.tracks.length) + "   ·   " + root.panel.strings.t("relatedCount").arg(related)
        }
        if (root.pick && root.modelData.plays !== undefined) {
          return root.panel.strings.t("listeningCounts").arg(root.modelData.plays).arg(root.modelData.skips) + "   ·   " + root.sourcePosition
        }
        if (root.pick) return root.panel.strings.t("trackId").arg(root.modelData.id) + "   ·   " + root.panel.strings.t("appearsIn").arg(root.modelData.appearances)
        return root.panel.strings.t(root.modelData.owned ? "myPlaylist" : "savedPlaylist")
          + (root.modelData.count === null ? "" : "   ·   " + root.panel.strings.t("trackCount").arg(root.modelData.count))
      }
      opacity: 0.72
      font.pixelSize: Style.font.bodySmall
    }
  }

  MouseArea {
    anchors.fill: parent
    hoverEnabled: true
    cursorShape: Qt.PointingHandCursor
    onPositionChanged: root.panel.row = root.index
    onClicked: root.panel.activate(root.index)
  }

  Button {
    id: action
    anchors.right: parent.right
    anchors.rightMargin: root.gap
    anchors.verticalCenter: parent.verticalCenter
    foreground: root.foreground
    fontFamily: root.panel.bar.fontFamily
    text: root.panel.small ? "" : root.actionText
    tooltipText: root.actionText
    iconText: root.preview ? "󰁔" : "󰏌"
    onClicked: root.panel.activate(root.index)
  }
}
