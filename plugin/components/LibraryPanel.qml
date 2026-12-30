import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "../lib/Library.js" as Library
import "../lib/Player.js" as Player

PanelKeyCatcher {
  id: root

  required property var bar
  required property var strings
  required property var service
  readonly property var library: service.library
  readonly property var music: service.music
  readonly property bool narrow: width < Style.space(750)
  readonly property bool small: width < Style.space(560) || height < Style.space(470)
  readonly property bool wrapSearch: width < Style.space(library.showPlaylists ? 725 : 585)
  readonly property int gap: Style.space(height < Style.space(420) ? 6 : 12)
  readonly property var results: Library.search(library.index, filter.text)
  readonly property var tabsModel: library.showPlaylists ? ["albums", "songs", "queue", "service"] : ["albums", "songs", "queue"]
  property int page: library.showPlaylists ? 3 : 0
  readonly property bool playlists: page === 3 && library.showPlaylists
  property bool daily: false
  property string mixKey: ""
  readonly property var mix: daily && mixKey ? library.mixes.find(item => item.id === mixKey) || null : null
  readonly property var matches: playlists ? Library.filterByTitle(mix ? mix.tracks : daily ? library.mixes : library.playlists, filter.text) : []
  readonly property bool loading: daily ? library.loadingMixes : library.loadingPlaylists
  onPlaylistsChanged: if (!playlists) daily = false
  readonly property var listing: playlists ? playlistView : songs
  onTabsModelChanged: if (page >= tabsModel.length) select(0)
  property string albumKey: ""
  readonly property var album: page === 0 ? library.index.byAlbum[albumKey] || null : null
  readonly property bool grid: page === 0 && !album
  readonly property bool editing: page === 2
  readonly property var cast: library.cast
  readonly property var receiver: cast ? cast.selected : null
  property bool choosing: false
  property int deviceIndex: 0
  readonly property bool soundControls: !playlists && !receiver && !!library.sound
  onCastChanged: if (!cast) choosing = false

  function toggleCast() {
    if (!cast) return
    forceActiveFocus()
    choosing = !choosing
    if (choosing) {
      deviceIndex = 0
      clearRevision = -1
      library.send({ op: "discover" })
    }
  }

  function chooseDevice(index) {
    if (!cast || cast.scanning || !cast.devices[index] || !cast.devices[index].online) return
    var device = cast.devices[index]
    if (!receiver || device.id !== receiver.id || cast.error || library.current < 0)
      library.send({ op: "cast", id: device.id })
    choosing = false
    if (playlists) select(0)
    forceActiveFocus()
  }

  function disconnectCast() {
    library.send({ op: "cast", id: "" })
    choosing = false
    forceActiveFocus()
  }
  readonly property string levelMode: library.sound ? library.sound.normalization : "off"
  readonly property var rows: editing ? library.queue : album ? album.tracks : results.tracks
  readonly property int count: playlists ? matches.length : grid ? results.albums.length : rows.length
  readonly property var playing: music.followingZbq ? null : library.queue[library.current] || null
  property int card: 0
  property int row: 0
  property bool enter: false
  property int clearRevision: -1

  signal minimizeRequested()
  signal dismissRequested()

  function select(index) {
    choosing = false
    forceActiveFocus()
    daily = false
    mixKey = ""
    if (index === 2 || playlists || index === 3) filter.clear()
    page = index
    if (page === 0) albumKey = ""
    row = editing ? Math.max(0, library.current) : 0
    clearRevision = -1
    Qt.callLater(reveal)
  }

  function showMixes() {
    if (!library.canMix) return
    select(3)
    daily = true
    library.readMixes()
  }

  function selectMix(id) {
    forceActiveFocus()
    filter.clear()
    mixKey = id
    row = 0
    Qt.callLater(reveal)
  }

  function reveal() {
    if (!count) return
    if (grid) cards.positionViewAtIndex(card, GridView.Contain)
    else listing.positionViewAtIndex(row, ListView.Contain)
  }

  function openAlbum(index) {
    forceActiveFocus()
    card = index
    albumKey = results.albums[index].key
    row = 0
    Qt.callLater(reveal)
  }

  function activate(index) {
    if (index < 0 || index >= count) return
    forceActiveFocus()
    if (grid) return openAlbum(index)
    row = index
    if (daily && !mix) return selectMix(matches[index].id)
    if (playlists) {
      library.openPlaylist(mix ? matches[index].source : matches[index].id)
      dismissRequested()
    } else if (editing) library.send({ op: "jump", index: row })
    else library.enqueue(rows, row)
  }

  function append(index) {
    if (playlists || editing || index < 0 || index >= count) return
    forceActiveFocus()
    library.enqueue(grid ? results.albums[index].tracks : [rows[index]])
  }

  function move(from, dy) {
    var to = from + dy
    if (!editing || to < 0 || to >= count) return
    forceActiveFocus()
    row = to
    library.send({ op: "move", from: from, to: to })
    reveal()
  }

  function remove(index) {
    if (!editing || index >= count) return
    forceActiveFocus()
    row = Math.max(0, Math.min(index, count - 2))
    library.send({ op: "remove", index: index })
  }

  function refresh() {
    if (choosing) {
      deviceIndex = 0
      library.send({ op: "discover" })
    } else if (daily) showMixes()
    else if (playlists) library.readPlaylists()
    else if (!library.scanning) library.send({ op: "refresh" })
  }

  function back() {
    if (choosing) choosing = false
    else if (clearRevision >= 0) clearRevision = -1
    else if (album) select(0)
    else if (!editing && filter.text) filter.clear()
    else if (mix) selectMix("")
    else if (daily) select(3)
    else dismissRequested()
  }

  onCountChanged: {
    if (grid) card = Math.max(0, Math.min(card, count - 1))
    else row = Math.max(0, Math.min(row, count - 1))
  }

  blocked: filter.activeFocus
  reorderable: editing && !choosing
  onCloseRequested: back()
  onTabRequested: direction => select((page + direction + tabsModel.length) % tabsModel.length)
  onMoveRequested: function(dx, dy) {
    if (choosing) {
      deviceIndex = Math.max(0, Math.min(devices.count - 1, deviceIndex + dx + dy))
      devices.positionViewAtIndex(deviceIndex, ListView.Contain)
      return
    }
    if (grid) card = Math.max(0, Math.min(count - 1, card + dx + dy * cards.columns))
    else if (dy) row = Math.max(0, Math.min(count - 1, row + dy))
    else if (album && dx < 0) select(0)
    else music.seekBy(dx * 5)
    reveal()
  }
  onReorderRequested: dy => move(row, dy)
  onDeleteRequested: if (!choosing) remove(row)
  onReturnRequested: enter = true
  onActivateRequested: {
    if (choosing) chooseDevice(deviceIndex)
    else if (enter) activate(grid ? card : row)
    else music.playPause()
    enter = false
  }
  onTextKey: function(key) {
    if (key === "c") return toggleCast()
    if (choosing) {
      if (key === "r") refresh()
      if (key === "0" && receiver) disconnectCast()
      if (/^[1-9]$/.test(key)) chooseDevice(Number(key) - 1)
      return
    }
    if (key === "/") {
      filter.forceActiveFocus()
      filter.selectAll()
    } else if (key === "a") append(grid ? card : row)
    else if (key === "q") select(2)
    else if (key === "z" && library.showPlaylists) select(3)
    else if (key === "d" && library.canMix) showMixes()
    else if (key === "g" && soundControls) library.changeSound(true)
    else if (key === "v" && soundControls) library.changeSound(false)
    else if (key === "b") minimizeRequested()
    else if (key === "n") music.next()
    else if (key === "p") music.previous()
    else if (key === "m") service.audio.toggleMute()
    else if (key === "r") refresh()
  }

  component Action: PanelActionButton {
    foreground: root.bar.foreground
    fontFamily: root.bar.fontFamily
    size: Style.space(30)
  }

  component LibraryButton: Button {
    foreground: root.bar.foreground
    fontFamily: root.bar.fontFamily
    horizontalPadding: Style.space(root.narrow ? 7 : 12)
  }

  Item {
    id: header
    width: parent.width
    height: Math.max(tabs.height, actions.height) + (root.wrapSearch ? filter.height + root.gap : 0)
    Row {
      id: tabs
      spacing: Style.space(4)
      Repeater {
        model: root.tabsModel
        LibraryButton {
          required property string modelData
          required property int index
          selected: root.page === index
          iconText: root.width < Style.space(565) ? "" : ["󰀥", "󰝚", "󰲹", "󰲸"][index]
          text: root.strings.t(modelData) + (index === 2 && root.library.queue.length ? "  " + root.library.queue.length : "")
          onClicked: root.select(index)
        }
      }
    }

    TextField {
      id: filter
      visible: !root.choosing
      anchors.right: root.wrapSearch ? parent.right : actions.left
      anchors.rightMargin: root.wrapSearch ? 0 : root.gap
      width: root.wrapSearch ? parent.width : Math.max(0, Math.min(Style.space(310), actions.x - tabs.width - 2 * root.gap))
      y: root.wrapSearch ? header.height - height : Math.round((tabs.height - height) / 2)
      font.family: root.bar.fontFamily
      foreground: root.bar.foreground
      placeholderText: width < Style.space(205) ? "   /" : "   " + root.strings.t(root.mix ? "searchSources" : root.playlists ? "searchPlaylists" : "search") + "   /"
      trailingPadding: clearSearch.width
      maximumLength: 180
      onTextChanged: {
        if (text && !root.playlists) root.page = 1
        root.card = 0
        root.row = 0
        Qt.callLater(root.reveal)
      }
      // Consume Return before focus changes. Otherwise the same key can
      // reach the panel and replace the queue with the first search result.
      Keys.priority: Keys.BeforeItem
      Keys.onReturnPressed: root.forceActiveFocus()
      Keys.onEnterPressed: root.forceActiveFocus()
      Keys.onDownPressed: root.forceActiveFocus()
      Keys.onEscapePressed: {
        clear()
        root.forceActiveFocus()
      }
      Action {
        id: clearSearch
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        visible: filter.text.length > 0
        iconText: "󰅖"
        tooltipText: root.strings.t("clearSearch")
        onClicked: filter.clear()
      }
    }
    Row {
      id: actions
      anchors.right: parent.right
      Action {
        visible: !!root.cast
        iconText: root.receiver ? "󰄙" : "󰄘"
        foreground: root.receiver || root.choosing ? Commons.Color.accent : root.bar.foreground
        tooltipText: root.strings.t("cast") + "  [C]"
        onClicked: root.toggleCast()
      }
      Action {
        enabled: root.choosing ? !root.cast.scanning : root.playlists ? !root.loading : !root.library.scanning
        visible: root.width > Style.space(385)
        iconText: "󰑐"
        tooltipText: root.strings.t(root.choosing ? "castRefresh" : root.daily ? "reloadMixes" : root.playlists ? "reloadPlaylists" : "rescan") + "  [R]"
        onClicked: root.refresh()
      }
      Action {
        iconText: "󰖰"
        tooltipText: root.strings.t("compact") + "  [B]"
        onClicked: root.minimizeRequested()
      }
      Action {
        iconText: "󰅖"
        tooltipText: root.strings.t("close")
        onClicked: root.dismissRequested()
      }
    }
  }

  PanelSeparator {
    id: rule
    anchors.top: header.bottom
    anchors.topMargin: root.gap
    foreground: root.bar.foreground
  }

  Item {
    id: outputBar
    anchors.top: rule.bottom
    width: parent.width
    visible: !!root.receiver || root.choosing
    height: visible ? Style.space(46) : 0
    Label {
      bar: root.bar
      anchors.left: parent.left
      anchors.leftMargin: Style.space(6)
      anchors.right: castActions.left
      anchors.rightMargin: root.gap
      anchors.verticalCenter: parent.verticalCenter
      font.bold: true
      color: root.cast && root.cast.error ? Commons.Color.urgent : Commons.Color.accent
      text: {
        if (!root.cast) return ""
        if (root.cast.error) return root.strings.t(root.cast.error)
        if (root.choosing) return root.strings.t(root.library.current >= 0 ? "castNow" : "castHint")
        return root.receiver ? "󰄙   " + root.strings.t(root.cast.loading ? "castLoading" : "castReady").arg(root.receiver.name) : ""
      }
    }
    Row {
      id: castActions
      anchors.right: parent.right
      anchors.verticalCenter: parent.verticalCenter
      spacing: root.gap
      LibraryButton {
        visible: !!root.receiver
        text: root.strings.t("castDisconnect")
        tooltipText: text + "  [C, 0]"
        onClicked: root.disconnectCast()
      }
      LibraryButton {
        visible: root.choosing
        iconText: "󰁍"
        text: root.small ? "" : root.strings.t("castBack")
        onClicked: root.toggleCast()
      }
    }
  }

  ListView {
    id: devices
    visible: root.choosing
    anchors.top: outputBar.bottom
    anchors.bottom: bottomRule.top
    width: parent.width
    clip: true
    model: visible && root.cast && !root.cast.scanning ? root.cast.devices : []
    spacing: Style.space(6)
    boundsBehavior: Flickable.StopAtBounds
    delegate: LibraryButton {
      required property int index
      required property var modelData
      width: devices.width
      height: Style.space(48)
      leftAlign: true
      enabled: modelData.online
      opacity: enabled ? 1 : 0.6
      selected: !!root.receiver && root.receiver.id === modelData.id
      hasCursor: root.deviceIndex === index
      iconText: selected ? "󰄙" : "󰄘"
      text: (index < 9 ? (index + 1) + "   " : "") + modelData.name
        + (modelData.name === modelData.model ? "" : "   ·   " + modelData.model)
        + (enabled ? "" : "   ·   " + root.strings.t("castOffline"))
      onHovered: hot => { if (hot) root.deviceIndex = index }
      onClicked: root.chooseDevice(index)
    }
    Label {
      bar: root.bar
      width: parent.width
      anchors.centerIn: parent
      horizontalAlignment: Text.AlignHCenter
      wrapMode: Text.Wrap
      visible: !devices.count
      text: root.strings.t(root.cast && root.cast.scanning ? "castScanning" : "castNone")
    }
  }

  Item {
    id: context
    visible: !root.choosing
    anchors.top: outputBar.bottom
    width: parent.width
    height: Style.space(44)

    LibraryButton {
      id: backButton
      anchors.verticalCenter: parent.verticalCenter
      visible: !!root.album || root.daily
      iconText: "󰁍"
      text: root.small ? "" : root.strings.t(root.mix ? "dailyMixes" : root.daily ? "service" : "albums")
      onClicked: root.mix ? root.selectMix("") : root.select(root.daily ? 3 : 0)
    }

    Label {
      bar: root.bar
      anchors.left: backButton.visible ? backButton.right : parent.left
      anchors.leftMargin: backButton.visible ? root.gap : Style.space(6)
      anchors.right: contextActions.left
      anchors.rightMargin: root.gap
      anchors.verticalCenter: parent.verticalCenter
      font.pixelSize: Style.font.bodySmall
      color: root.library.failed ? Commons.Color.urgent : root.bar.foreground
      opacity: root.library.failed ? 1 : 0.75
      text: {
        if (root.mix) return root.strings.t("mixNumber").arg(root.mix.rank) + "   ·   " + root.mix.title
        if (root.daily) return root.strings.t("dailyMixes") + "   ·   " + Qt.formatDate(new Date(), "yyyy-MM-dd")
        if (root.playlists) return root.strings.t("playlistCount").arg(root.count)
        if (root.library.failed) return root.strings.t("editFailed")
        if (root.library.scanning) return root.strings.t("scanning")
        if (root.album && root.small) return root.album.title + "  ·  " + root.album.artist
        var total = root.strings.t(root.grid ? "albumCount" : "trackCount").arg(root.count)
        if (root.grid) total += "   ·   " + root.strings.t("trackCount").arg(root.results.tracks.length)
        if (root.album) total += "   ·   " + Player.formatTime(root.album.seconds)
        if (root.library.skipped && !root.editing) total += "   ·   " + root.strings.t("skipped").arg(root.library.skipped)
        return total
      }
    }

    Row {
      id: contextActions
      anchors.right: parent.right
      anchors.verticalCenter: parent.verticalCenter
      spacing: root.gap
      Label {
        bar: root.bar
        visible: !root.narrow && root.count > 0 && !root.soundControls
        anchors.verticalCenter: parent.verticalCenter
        opacity: 0.74
        font.pixelSize: Style.font.bodySmall
        text: root.strings.t(root.mix ? "sourceHint" : root.daily ? (root.library.personalized ? "personalizedHint" : "previewHint") : root.playlists ? "playlistHint" : root.editing ? "editHint" : root.grid ? "albumHint" : "trackHint")
      }
      LibraryButton {
        visible: root.soundControls
        selected: !!root.library.sound && root.library.sound.gapless
        iconText: selected ? "󰄬" : "󰄱"
        text: root.small ? "" : root.strings.t("gapless")
        tooltipText: root.strings.t("gaplessHint") + "  [G]"
        onClicked: root.library.changeSound(true)
      }
      LibraryButton {
        visible: root.soundControls
        selected: root.levelMode !== "off"
        iconText: root.library.analyzing ? "󰑐" : "󰓃"
        text: (root.narrow ? "" : root.strings.t("normalization") + "  ·  ")
          + root.strings.t(({ off: "levelOff", track: "levelTrack", album: "levelAlbum" })[root.levelMode])
        tooltipText: root.strings.t(root.library.analyzing ? "analyzingLevels" : "normalizationHint") + "  [V]"
          + (selected && root.library.gainDb !== null ? "  ·  " + root.library.gainDb.toFixed(1) + " dB" : "")
        onClicked: root.library.changeSound(false)
      }
      LibraryButton {
        visible: root.playlists && root.library.canMix && !root.daily
        iconText: "󰒟"
        text: root.strings.t("dailyMixes")
        tooltipText: root.strings.t("previewHint") + "  [D]"
        onClicked: root.showMixes()
      }
      LibraryButton {
        visible: root.editing && root.count > 0
        iconText: "󰆴"
        text: root.strings.t(root.clearRevision === root.library.revision ? "confirmClear" : "clearQueue")
        onClicked: {
          if (root.clearRevision === root.library.revision) {
            root.library.send({ op: "clear" })
            root.clearRevision = -1
          } else {
            root.clearRevision = root.library.revision
            resetClear.restart()
          }
        }
        Timer { id: resetClear; interval: 3000; onTriggered: root.clearRevision = -1 }
      }
      LibraryButton {
        visible: !!root.album && root.small
        iconText: "󰐊"
        tooltipText: root.strings.t("playAlbum")
        onClicked: root.activate(0)
      }
      LibraryButton {
        visible: !!root.album && root.small
        iconText: "󰐕"
        tooltipText: root.strings.t("addAlbum")
        onClicked: root.library.enqueue(root.rows)
      }
    }
  }

  Item {
    id: body
    visible: !root.choosing
    clip: true
    anchors.top: context.bottom
    anchors.bottom: bottomRule.top
    anchors.bottomMargin: root.gap
    width: parent.width

    GridView {
      id: cards
      visible: root.grid
      anchors.fill: parent
      clip: true
      boundsBehavior: Flickable.StopAtBounds
      readonly property bool shortView: height < Style.space(275)
      readonly property int columns: Math.max(1, Math.round(width / Style.space(shortView ? 300 : 195)))
      cellWidth: Math.floor(width / columns)
      cellHeight: shortView ? Style.space(64) : cellWidth + Style.space(46)
      model: visible ? root.results.albums : []
      onModelChanged: if (visible) Qt.callLater(root.reveal)
      delegate: CursorSurface {
        id: tile
        required property int index
        required property var modelData
        width: cards.cellWidth
        height: cards.cellHeight - Style.space(4)
        foreground: root.bar.foreground
        hasCursor: root.card === index
        RecordCover {
          id: picture
          width: cards.shortView ? Style.space(44) : parent.width - Style.space(18)
          x: Style.space(9)
          y: Style.space(9)
          artUrl: root.service.config.panel.showAlbumArt ? tile.modelData.cover : ""
          albumKey: tile.modelData.key
        }
        Column {
          x: cards.shortView ? picture.width + Style.space(22) : picture.x
          y: cards.shortView ? (parent.height - height) / 2 : picture.y + picture.height + Style.space(4)
          width: parent.width - x - Style.space(9)
          spacing: Style.space(4)
          Label {
            width: parent.width
            bar: root.bar
            text: tile.modelData.title || root.strings.t("unknownAlbum")
            color: root.playing && root.playing.key === tile.modelData.key ? Commons.Color.accent : root.bar.foreground
            font.bold: true
            font.pixelSize: Style.font.subtitle
          }
          Label {
            width: parent.width
            bar: root.bar
            text: tile.modelData.artist || root.strings.t("unknownArtist")
            opacity: 0.72
          }
        }
        MouseArea {
          anchors.fill: parent
          hoverEnabled: true
          cursorShape: Qt.PointingHandCursor
          onPositionChanged: root.card = tile.index
          onClicked: root.openAlbum(tile.index)
        }
        Rectangle {
          visible: tile.hasCursor && !cards.shortView
          anchors.right: parent.right
          anchors.top: parent.top
          anchors.margins: Style.space(14)
          color: Commons.Color.popups.background
          radius: Style.cornerRadius
          width: shortcuts.width
          height: shortcuts.height
          Row {
            id: shortcuts
            Action {
              iconText: "󰐊"
              tooltipText: root.strings.t("playAlbum")
              onClicked: {
                root.forceActiveFocus()
                root.library.enqueue(tile.modelData.tracks, 0)
              }
            }
            Action {
              iconText: "󰐕"
              tooltipText: root.strings.t("addAlbum")
              onClicked: root.append(tile.index)
            }
          }
        }
      }
    }

    Column {
      id: albumSummary
      visible: !!root.album && !root.small
      width: visible ? Math.max(0, Math.min(Style.space(244), Math.round(parent.width * 0.31), parent.height - Style.space(166))) : 0
      spacing: root.gap
      RecordCover {
        width: parent.width
        artUrl: root.album && root.service.config.panel.showAlbumArt ? root.album.cover : ""
        albumKey: root.albumKey
      }
      TrackInfo {
        width: parent.width
        bar: root.bar
        track: { "title": root.album ? root.album.title : "", "artist": root.album ? root.album.artist : "", "album": root.album ? root.album.year : "" }
      }
      Row {
        spacing: Style.space(6)
        LibraryButton {
          iconText: "󰐊"
          selected: true
          text: root.strings.t("play")
          tooltipText: root.strings.t("playAlbum")
          onClicked: root.activate(0)
        }
        LibraryButton {
          iconText: "󰐕"
          bordered: true
          tooltipText: root.strings.t("addAlbum")
          onClicked: root.library.enqueue(root.rows)
        }
      }
    }

    ListView {
      id: songs
      visible: !root.grid && !root.playlists
      anchors.left: albumSummary.right
      anchors.leftMargin: albumSummary.visible ? Style.space(24) : 0
      anchors.right: parent.right
      height: parent.height
      clip: true
      boundsBehavior: Flickable.StopAtBounds
      model: visible ? root.rows : []
      onModelChanged: if (visible) Qt.callLater(root.reveal)
      delegate: SongRow {
        width: songs.width
        panel: root
      }
    }

    ListView {
      id: playlistView
      visible: root.playlists
      anchors.fill: parent
      clip: true
      boundsBehavior: Flickable.StopAtBounds
      model: root.matches
      onVisibleChanged: if (visible) root.library.readPlaylists()
      Component.onCompleted: if (visible) root.library.readPlaylists()
      delegate: PlaylistRow {
        width: playlistView.width
        panel: root
      }
    }

    Column {
      anchors.centerIn: parent
      visible: root.count === 0
      spacing: root.gap
      width: parent.width
      Label {
        bar: root.bar
        anchors.horizontalCenter: parent.horizontalCenter
        text: root.editing ? "󰲹" : "󰓇"
        color: Commons.Color.accent
        font.pixelSize: Style.font.displayLarge * 2
      }
      Label {
        bar: root.bar
        width: parent.width
        horizontalAlignment: Text.AlignHCenter
        font.pixelSize: Style.font.heading
        font.bold: true
        text: {
          if (root.playlists) {
            if (root.loading) return root.strings.t("loadingPlaylists")
            if (filter.text) return root.strings.t("noResults")
            if (root.daily) return root.strings.t(root.library.mixFailed ? "mixFailed" : "noMixes")
            return root.strings.t("noPlaylists")
          }
          return root.strings.t(root.editing ? "emptyQueue" : root.library.scanning ? "scanning" : filter.text ? "noResults" : "emptyLibrary")
        }
      }
      Label {
        bar: root.bar
        width: parent.width
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        opacity: 0.7
        text: root.strings.t(root.daily ? "mixHelp" : root.playlists ? "playlistHelp" : root.editing ? "emptyQueueHint" : filter.text ? "searchHint" : "emptyLibraryHint")
      }
    }
  }

  PanelSeparator {
    id: bottomRule
    anchors.bottom: transport.top
    anchors.bottomMargin: root.gap
    foreground: root.bar.foreground
  }

  Item {
    id: transport
    anchors.bottom: parent.bottom
    width: parent.width
    height: Math.max(controls.height, Style.space(52))
    RecordCover {
      id: thumbnail
      width: visible ? parent.height : 0
      visible: (!!root.playing || root.music.followingZbq && !!root.music.track) && root.width >= Style.space(465)
      artUrl: root.music.track && root.service.config.panel.showAlbumArt ? root.music.track.artUrl : ""
      albumKey: root.playing && root.playing.key || ""
    }
    Column {
      anchors.left: thumbnail.right
      anchors.leftMargin: root.gap
      anchors.right: controls.left
      anchors.rightMargin: root.gap
      anchors.verticalCenter: parent.verticalCenter
      spacing: Style.space(4)
      Label {
        bar: root.bar
        width: parent.width
        text: root.music.track ? root.music.track.title : root.strings.t("nothingPlaying")
        font.bold: true
        font.pixelSize: Style.font.subtitle
      }
      Label {
        bar: root.bar
        width: parent.width
        visible: !!text
        text: root.music.track ? (root.music.followingZbq ? "ZBQ  ·  " : "") + root.music.track.artist : ""
        opacity: 0.7
      }
    }
    MediaControls {
      id: controls
      x: root.narrow ? parent.width - width : Math.round((parent.width - width) / 2)
      anchors.verticalCenter: parent.verticalCenter
      bar: root.bar
      strings: root.strings
      music: root.music
    }
    SeekBar {
      anchors.left: controls.right
      anchors.leftMargin: Style.space(36)
      anchors.right: parent.right
      anchors.verticalCenter: parent.verticalCenter
      visible: !root.narrow && duration > 0
      bar: root.bar
      music: root.music
    }
  }
}
