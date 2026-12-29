import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// The output in use, and on a click every other one to choose from.
Column {
  id: root

  required property var bar
  required property var strings
  required property var audio
  property bool showRate: true
  property bool expanded: false
  readonly property bool hasChoice: audio.outputs.length > 1

  spacing: Style.space(4)

  Item {
    width: parent.width
    implicitHeight: header.implicitHeight

    PanelSectionHeader {
      id: header
      text: root.strings.t("output")
      foreground: root.bar.foreground
      fontFamily: root.bar.fontFamily
    }

    Label {
      bar: root.bar
      anchors.right: parent.right
      anchors.verticalCenter: parent.verticalCenter
      visible: root.showRate && root.audio.rateLabel !== ""
      text: root.strings.t("outputRate").arg(root.audio.rateLabel)
      opacity: 0.7
      font.pixelSize: Style.font.caption
    }
  }

  Repeater {
    model: root.expanded ? root.audio.outputs : root.audio.outputs.filter(function(output) { return output.active })

    CursorSurface {
      id: row
      required property var modelData

      width: root.width
      implicitHeight: label.implicitHeight + Style.spacing.xl
      foreground: root.bar.foreground
      hasCursor: pointer.containsMouse && root.hasChoice
      current: modelData.active && root.expanded

      Label {
        id: glyph
        bar: root.bar
        anchors.left: parent.left
        anchors.leftMargin: Style.space(6)
        anchors.verticalCenter: parent.verticalCenter
        width: Style.space(22)
        horizontalAlignment: Text.AlignHCenter
        text: row.modelData.glyph
        font.pixelSize: Style.font.icon
      }

      Label {
        id: label
        bar: root.bar
        anchors.left: glyph.right
        anchors.right: chevron.left
        anchors.margins: Style.space(8)
        anchors.verticalCenter: parent.verticalCenter
        text: row.modelData.label
        font.bold: row.modelData.active && root.expanded
      }

      Label {
        id: chevron
        bar: root.bar
        anchors.right: parent.right
        anchors.rightMargin: Style.space(6)
        anchors.verticalCenter: parent.verticalCenter
        visible: row.modelData.active && root.hasChoice
        text: root.expanded ? "󰅃" : "󰅀"
        font.pixelSize: Style.font.icon
        opacity: 0.6
      }

      MouseArea {
        id: pointer
        anchors.fill: parent
        hoverEnabled: true
        enabled: root.hasChoice
        cursorShape: Qt.PointingHandCursor
        onClicked: {
          if (!row.modelData.active) root.audio.selectOutput(row.modelData.name)
          root.expanded = !root.expanded
        }
      }

      PanelToolTip {
        visible: pointer.containsMouse && !root.expanded
        text: root.strings.t("chooseOutput")
        fontFamily: root.bar.fontFamily
      }
    }
  }
}
