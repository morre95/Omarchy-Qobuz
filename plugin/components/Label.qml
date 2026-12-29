import QtQuick
import qs.Commons

// One line of text in the panel's font. Always plain text: most of it is
// metadata from outside, which must not be read as markup.
Text {
  required property var bar

  textFormat: Text.PlainText
  color: bar.foreground
  font.family: bar.fontFamily
  font.pixelSize: Style.font.body
  elide: Text.ElideRight
}
