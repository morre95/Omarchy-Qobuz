import QtQuick
import qs.Commons
import qs.Ui

// Everything inside the panel's card. Takes the keyboard while it is open:
// Space plays and pauses, Left and Right seek, Up and Down change the volume,
// n and p skip, m mutes, o opens the player, Escape closes.
PanelKeyCatcher {
  id: root

  required property var bar
  required property var strings
  required property var service
  // The most room there is. The cover gives up its size to keep the controls
  // on screen, and goes when it would be smaller than a thumbnail.
  required property real maxHeight
  readonly property real artSize: Math.min(width, maxHeight - header.implicitHeight - controls.implicitHeight - 2 * content.spacing)
  readonly property bool showArt: options.showAlbumArt && !!music.track && artSize >= Style.space(64)

  readonly property var music: service.music
  readonly property var audio: service.audio
  readonly property var playing: music.followingZbq ? null : service.library.queue[service.library.current] || null
  readonly property var options: service.config.panel

  signal openPlayerRequested()
  signal libraryRequested()

  implicitHeight: content.implicitHeight

  onMoveRequested: function(dx, dy) {
    if (dx !== 0) music.seekBy(dx * 5)
    else audio.stepVolume(-dy)
  }
  onActivateRequested: music.playPause()
  onTextKey: function(key) {
    if (key === "b" && service.library.available) libraryRequested()
    else if (key === "n") music.next()
    else if (key === "p") music.previous()
    else if (key === "m") audio.toggleMute()
    else if (key === "o" && (!music.running || music.canRaise)) openPlayerRequested()
  }

  Flickable {
    anchors.fill: parent
    contentHeight: content.implicitHeight
    interactive: contentHeight > height
    clip: interactive

    Column {
      id: content
      width: parent.width
      spacing: Style.space(14)

      PanelHeader {
        id: header
        width: parent.width
        bar: root.bar
        strings: root.strings
        canOpenPlayer: root.music.canRaise
        hasLibrary: root.service.library.available
        onLibraryRequested: root.libraryRequested()
        onOpenPlayerRequested: root.openPlayerRequested()
        onCloseRequested: root.closeRequested()
      }

      RecordCover {
        visible: root.showArt && !!root.playing
        width: visible ? root.artSize : 0
        anchors.horizontalCenter: parent.horizontalCenter
        artUrl: visible && root.music.track ? root.music.track.artUrl : ""
        albumKey: root.playing && root.playing.key || ""
      }

      AlbumArt {
        visible: root.showArt && !root.playing
        width: visible ? root.artSize : 0
        anchors.horizontalCenter: parent.horizontalCenter
        bar: root.bar
        artUrl: visible && root.music.track ? root.music.track.artUrl : ""
      }

      Column {
        id: controls
        width: parent.width
        spacing: Style.space(14)

        EmptyState {
          width: parent.width
          visible: !root.music.track
          bar: root.bar
          strings: root.strings
          music: root.music
          command: root.service.config.player.command[0]
        }

        TrackInfo {
          width: parent.width
          visible: !!root.music.track
          bar: root.bar
          track: root.music.track || { title: "", artist: "", album: "" }
          showAlbum: root.options.showAlbum
        }

        SeekBar {
          width: parent.width
          bar: root.bar
          music: root.music
        }

        MediaControls {
          anchors.horizontalCenter: parent.horizontalCenter
          visible: !!root.music.track
          bar: root.bar
          strings: root.strings
          music: root.music
        }

        PanelSeparator { foreground: root.bar.foreground }

        VolumeControl {
          width: parent.width
          bar: root.bar
          strings: root.strings
          audio: root.audio
          maximum: root.service.config.audio.maxVolume
          step: root.service.config.audio.volumeStep
        }

        AudioOutputs {
          width: parent.width
          visible: root.options.showAudioDevice
          bar: root.bar
          strings: root.strings
          audio: root.audio
          showRate: root.options.showAudioQuality
        }
      }
    }
  }
}
