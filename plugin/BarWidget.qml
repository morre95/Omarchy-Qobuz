import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "components"
import "lib/Player.js" as Player

// The current track in the bar, and the music panel that hangs from it. Every
// monitor's bar has its own copy; what they show lives in Service.qml.
Panel {
  id: root
  moduleName: "morre95.qobuz"
  // Opened through the shell, which picks the copy on the focused monitor.
  manageIpc: false

  readonly property var service: bar && bar.shell ? bar.shell.serviceFor(moduleName) : null
  // The panel's own reference. When the plugin reloads, the shell takes the
  // service away before the widget, and the panel is still fading out.
  property var panelService: null
  readonly property var music: service ? service.music : null
  readonly property var track: music ? music.track : null
  readonly property string label: track ? Player.barLabel(track, service.config.bar) : ""

  readonly property bool widthLimited: popup.screenW > 0 && popup.screenW < Style.space(760)
  property real wheelRemainder: 0

  visible: !!track || !!service && (service.config.bar.showWhenStopped || service.library.available)
  implicitWidth: visible ? button.implicitWidth : 0
  implicitHeight: button.implicitHeight

  function openPlayer() {
    music.launch()
    close()
  }

  function press(mouseButton) {
    if (!service) return
    if (mouseButton === Qt.RightButton) music.playPause()
    else if (mouseButton === Qt.MiddleButton) music.next()
    else if (!opened && !music.running && !music.starting && music.installed) {
      music.launch()
      if (Player.launchesLibrary(service.config.player.command)) toggle()
    }
    else toggle()
  }

  function scroll(delta) {
    if (!service) return
    var action = service.config.bar.scrollAction
    if (action === "none") return
    var wheel = Util.wheelSteps(wheelRemainder, delta)
    wheelRemainder = wheel.remainder
    if (wheel.steps === 0) return
    if (action === "track") {
      if (wheel.steps > 0) music.previous()
      else music.next()
    } else if (service.audio.stepVolume(wheel.steps)) {
      bar.showTooltip(button, translations.t("volume").arg(Commons.I18n.formatNumber(service.audio.volume)))
    }
  }

  function tooltip() {
    if (!music) return ""
    if (!track) return translations.t(music.starting ? "starting" : music.running ? "nothingPlaying" : music.installed ? "tooltipStart" : "notInstalled")
    var lines = [track.title, track.artist, track.album].filter(Boolean)
    if (!music.playing) lines.push(translations.t("tooltipPaused"))
    return lines.join("\n")
  }

  onServiceChanged: if (service) panelService = service

  onOpenedChanged: {
    if (!service) return
    service.audio.watching = opened
    if (opened && !music.running) music.checkInstalled()
  }

  // The shell tells bar widgets, but not services, when the screen is locked.
  Binding {
    target: root.service ? root.service.automations : null
    property: "sessionLocked"
    value: !!root.bar && root.bar.sessionLocked
    restoreMode: Binding.RestoreNone
  }

  Commons.Translations {
    id: translations
    directory: Qt.resolvedUrl("i18n")
  }

  WidgetButton {
    id: button
    anchors.fill: parent
    bar: root.bar
    text: root.label === "" || root.bar && (root.bar.vertical || root.widthLimited) ? "󰝚" : "󰝚  " + root.label
    dimmed: !root.music || !root.music.playing
    tooltipText: root.tooltip()
    onPressed: function(mouseButton) { root.press(mouseButton) }
    onWheelMoved: function(delta) { root.scroll(delta) }
  }

  KeyboardPanel {
    id: popup
    anchorItem: button
    owner: root
    bar: root.bar
    open: root.opened && !!root.service
    focusTarget: popup.loadedContent ? popup.loadedContent.keyTarget : null
    centerOnBar: !!popup.loadedContent && popup.loadedContent.expanded
    contentWidth: popup.fittedContentWidth(Style.space(centerOnBar ? 960 : root.service ? root.service.config.panel.width : 380))
    contentHeight: popup.fittedContentHeight(popup.loadedContentHeight)

    content: PlayerPanel {
      anchors.fill: parent
      bar: root.bar
      strings: translations
      service: root.panelService
      maxHeight: popup.fittedContentHeight(popup.screenH) - popup.verticalContentInset
      onCloseRequested: root.close()
      onTabRequested: function(direction) { root.switchPanel(direction) }
      onOpenPlayerRequested: root.openPlayer()
    }
  }
}
