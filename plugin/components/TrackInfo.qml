import QtQuick
import qs.Commons

Column {
  id: root

  required property var bar
  required property var track
  property bool showAlbum: true

  spacing: Style.space(3)

  Label {
    bar: root.bar
    width: parent.width
    text: root.track.title || root.track.artist
    font.pixelSize: Style.font.heading
    font.bold: true
    maximumLineCount: 2
    wrapMode: Text.Wrap
  }

  Label {
    bar: root.bar
    width: parent.width
    visible: root.track.title !== "" && text !== ""
    text: root.track.artist
    opacity: 0.85
    font.pixelSize: Style.font.subtitle
  }

  Label {
    bar: root.bar
    width: parent.width
    visible: root.showAlbum && text !== ""
    text: root.track.album
    opacity: 0.65
    font.pixelSize: Style.font.bodySmall
  }
}
