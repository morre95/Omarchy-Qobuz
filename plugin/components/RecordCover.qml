import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "../lib/Player.js" as Player

// Records without artwork get a repeatable print based on the album name.
// The small list and transport thumbnails use the same print as the grid.
Item {
  id: root

  required property string albumKey
  required property string artUrl
  implicitHeight: width

  readonly property int seed: {
    var hash = 0
    for (var i = 0; i < albumKey.length; i++) hash = (hash * 31 + albumKey.charCodeAt(i)) | 0
    return hash & 0x7fffffff
  }
  readonly property color ink: [Commons.Color.accent, Commons.Color.warning, Commons.Color.urgent, Commons.Color.foreground][seed % 4]
  readonly property color paper: Commons.Color.background
  readonly property color detail: seed % 4 === 1 ? Commons.Color.urgent : Commons.Color.accent

  Canvas {
    id: artwork
    anchors.fill: parent
    antialiasing: true
    visible: cover.status !== Image.Ready
    onVisibleChanged: if (visible) requestPaint()
    Connections {
      target: root
      function onSeedChanged() { artwork.requestPaint() }
      function onInkChanged() { artwork.requestPaint() }
      function onPaperChanged() { artwork.requestPaint() }
      function onDetailChanged() { artwork.requestPaint() }
    }

    onPaint: {
      if (!visible || width < 1 || height < 1) return
      var ctx = getContext("2d")
      ctx.reset()
      ctx.scale(width / 200, height / 200)
      var seed = root.seed
      var ink = root.ink
      var paper = root.paper
      var detail = root.detail
      function circle(x, y, radius, color) {
        ctx.fillStyle = color
        ctx.beginPath()
        ctx.arc(x, y, radius, 0, Math.PI * 2)
        ctx.fill()
      }
      var gradient = ctx.createLinearGradient(0, 0, 120, 200)
      gradient.addColorStop(0, ink)
      gradient.addColorStop(1, paper)
      ctx.fillStyle = gradient
      ctx.fillRect(0, 0, 200, 200)
      var mode = (seed >> 3) % 4
      var i
      if (mode === 0) {
        circle(60 + seed % 84, 74, 43, ink)
        for (i = 0; i < 10; i++) {
          ctx.fillStyle = i % 2 ? paper : detail
          ctx.beginPath()
          ctx.moveTo(-2, 100 + i * 11)
          ctx.bezierCurveTo(100, 50 + i * 15, 110, 150 + i * 5, 202, 88 + i * 14)
          ctx.lineTo(202, 205)
          ctx.lineTo(-2, 205)
          ctx.fill()
        }
      } else if (mode === 1) {
        var x = 70 + (seed >> 5) % 70
        var y = 55 + (seed >> 8) % 80
        for (i = 0; i < 14; i++) circle(x, y + i * 2, 120 - i * 8, i % 2 ? ink : paper)
        circle(x, y + 26, 10, paper)
      } else if (mode === 2) {
        ctx.translate(100, 100)
        ctx.rotate((seed % 90 - 45) * Math.PI / 180)
        for (i = -9; i < 10; i++) {
          ctx.fillStyle = i % 2 ? paper : ink
          ctx.fillRect(14 * i, -144, 9, 288)
        }
        circle(0, 0, 62, paper)
        circle(0, -20, 42, detail)
      } else {
        ctx.translate(100, 100)
        ctx.rotate(((seed >> 5) % 8) * Math.PI / 4)
        ctx.translate(-100, -100)
        circle(85, 100, 85, paper)
        circle(115, 100, 85, ink)
        for (i = 0; i < 14; i++) circle(125 - i * 3, 98, 67 - i * 5, i % 2 ? ink : paper)
      }
    }
  }

  SizedImage {
    id: cover
    anchors.fill: parent
    crop: true
    url: root.visible ? Player.safeArtUrl(root.artUrl) : ""
  }
}
