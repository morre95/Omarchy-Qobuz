import QtQuick
import qs.Commons
import qs.Ui

Item {
  id: root

  required property var bar
  required property var strings
  property bool canOpenPlayer: false

  signal openPlayerRequested()
  signal closeRequested()

  implicitHeight: buttons.implicitHeight

  PanelSectionHeader {
    anchors.left: parent.left
    anchors.verticalCenter: parent.verticalCenter
    text: root.strings.t("service").toUpperCase()
    foreground: root.bar.foreground
    fontFamily: root.bar.fontFamily
    font.letterSpacing: 1.2
  }

  Row {
    id: buttons
    anchors.right: parent.right
    spacing: Style.space(4)

    PanelActionButton {
      visible: root.canOpenPlayer
      iconText: "󰏌"
      tooltipText: root.strings.t("openPlayer")
      foreground: root.bar.foreground
      fontFamily: root.bar.fontFamily
      onClicked: root.openPlayerRequested()
    }

    PanelActionButton {
      iconText: "󰅖"
      tooltipText: root.strings.t("close")
      foreground: root.bar.foreground
      fontFamily: root.bar.fontFamily
      onClicked: root.closeRequested()
    }
  }
}
