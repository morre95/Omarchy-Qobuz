import QtQuick
import Quickshell
import Quickshell.Io
import qs.Commons
import "../lib/Config.js" as Config

// The user's ~/.config/omarchy-qobuz/config.json over the shipped defaults,
// re-read whenever the file is saved.
Item {
  id: root

  readonly property string configHome: Quickshell.env("XDG_CONFIG_HOME") || (Quickshell.env("HOME") + "/.config")
  readonly property string directory: configHome + "/omarchy-qobuz"

  readonly property var parsed: Config.parse(defaultsFile.text, userFile.text)
  readonly property var errors: parsed.errors

  readonly property var player: parsed.config.player
  readonly property var bar: parsed.config.bar
  readonly property var panel: parsed.config.panel
  readonly property var audio: parsed.config.audio
  readonly property var automations: parsed.config.automations
  readonly property string logLevel: parsed.config.logging.level

  onErrorsChanged: {
    for (var i = 0; i < errors.length; i++) warn("config: " + errors[i])
  }

  function warn(message) {
    if (logLevel !== "off") console.warn("omarchy-qobuz: " + message)
  }

  function info(message) {
    if (logLevel === "info") console.info("omarchy-qobuz: " + message)
  }

  WatchedFile {
    id: defaultsFile
    path: String(Qt.resolvedUrl("../../config/config.json")).replace(/^file:\/\//, "")
  }

  WatchedFile {
    id: userFile
    path: root.directory + "/config.json"
  }

  // A file can only be watched for in a directory that exists.
  Process {
    running: true
    command: ["mkdir", "-p", root.directory]
    onExited: userFile.reread()
  }
}
