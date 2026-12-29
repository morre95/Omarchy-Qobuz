import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// The cover, square whatever shape the picture has, or a note while there is
// none. SizedImage decodes at the size drawn, and drops the old picture as
// soon as the address changes, so a cover never outlives its track.
BorderSurface {
  id: root

  required property var bar
  property string artUrl: ""

  implicitHeight: width
  radius: Style.cornerRadius
  color: Style.normalFillFor(bar.foreground, Commons.Color.accent)
  borderSpec: Border.controlSpec("normal", bar.foreground, Commons.Color.accent)

  Label {
    bar: root.bar
    anchors.centerIn: parent
    visible: cover.status !== Image.Ready
    text: "󰝚"
    font.pixelSize: Math.round(root.width * 0.22)
    opacity: 0.35
  }

  SizedImage {
    id: cover
    anchors.fill: parent
    anchors.margins: 1
    crop: true
    url: root.artUrl
    opacity: status === Image.Ready ? 1 : 0
    Behavior on opacity { NumberAnimation { duration: Style.duration(180); easing.type: Easing.OutCubic } }
  }
}
