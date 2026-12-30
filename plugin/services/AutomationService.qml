import QtQuick
import Quickshell
import qs.Commons
import "../lib/Automation.js" as Automation

// Turns changes in the player, the audio output, the lock screen and the theme
// into events, and runs the automations the user has switched on.
Item {
  id: root

  required property var config
  required property var music
  required property var audio

  // Reported by the bar widget, the only part of a plugin the shell tells.
  property bool sessionLocked: false

  readonly property var switches: config.automations
  readonly property string scripts: String(Qt.resolvedUrl("../scripts")).replace(/^file:\/\//, "")

  property var session: Automation.emptySession()
  readonly property bool historyEnabled: switches.listeningHistory
  property bool interrupted: false
  property double nextAt: 0
  onHistoryEnabledChanged: {
    session = Automation.emptySession()
    nextAt = 0
    interrupted = false
    settle.restart()
  }
  property string announcedKey: ""
  property string announcedStatus: "not-running"
  property var lockPause: null
  property var output: null
  property bool outputLeaving: false

  function emit(event) {
    config.info("event " + event)
    if (!switches.hooks) return
    var track = music.track || {}
    Quickshell.execDetached({
      command: [scripts + "/run-hooks", config.directory + "/hooks", event],
      environment: Automation.hookEnvironment(event, {
        status: music.status,
        title: track.title,
        artist: track.artist,
        album: track.album,
        art_url: track.artUrl,
        track_url: track.url,
        duration: Math.round(track.duration || 0),
        output: audio.sinkLabel,
        theme: themeName.text.trim()
      })
    })
  }

  // ------------------------------------------------------------- playback

  // A player sends title, artist, cover and state one at a time. Reading them
  // once they settle makes one event of one change.
  Timer {
    id: settle
    interval: 250
    onTriggered: root.syncPlayback()
  }

  Connections {
    target: root.music
    function onTrackKeyChanged() { settle.restart() }
    function onStatusChanged() { settle.restart() }
    function onPlayerChanged() { root.interrupted = true; settle.restart() }
    function onNextRequested() { if (root.historyEnabled) root.nextAt = Date.now() }
    function onSeekRequested() { root.interrupted = true }
  }

  function syncPlayback() {
    var status = music.status
    var previousStatus = announcedStatus
    var trackChanged = music.trackKey !== announcedKey
    announcedStatus = status
    announcedKey = music.trackKey

    recordSession()

    if (previousStatus === "not-running" && status !== "not-running") emit("player-connected")
    if (trackChanged && music.trackKey !== "") {
      emit("track-changed")
      if (switches.trackNotifications && status === "playing") notifyTrack()
    }
    if (status !== previousStatus) {
      if (status === "playing") emit("playback-started")
      else if (status === "paused") emit("playback-paused")
      else if (previousStatus === "playing" || previousStatus === "paused") emit("playback-stopped")
      if (status === "not-running") emit("player-disconnected")
    }

    // Anything that started the music while the screen was locked has taken
    // over from the automation, and a player that quit cannot be resumed.
    if (status === "playing" && previousStatus !== "playing" || status === "not-running") lockPause = null
  }

  function recordSession() {
    if (!historyEnabled) return
    var now = Date.now()
    var track = music.track
    // Cover updates and more detailed tags can arrive after the track URL.
    var link = track && track.url ? track.url.split(/[?#]/)[0] : ""
    var key = track ? JSON.stringify([music.player.dbusName, /\/track\/[1-9][0-9]*\/?$/.test(link) ? link : music.trackKey]) : ""
    var step = Automation.advanceSession(session, key, track, music.playing, now)
    var event = Automation.listeningEvent(session, step, interrupted, nextAt, now)
    if (session.key !== key) {
      interrupted = music.position() > 3
      nextAt = 0
    }
    session = step.session
    if (event) Quickshell.execDetached({
      command: ["/usr/bin/python3", scripts + "/history.py", "add"],
      environment: { OMARCHY_QOBUZ_PLAY: JSON.stringify(event) }
    })
  }

  function notifyTrack() {
    var track = music.track
    var command = ["notify-send", "--app-name=Qobuz", "--icon=audio-x-generic", "--transient",
      "--hint=string:x-canonical-private-synchronous:omarchy-qobuz"]
    if (track.artUrl.indexOf("file://") === 0) command.push("--hint=string:image-path:" + track.artUrl)
    Quickshell.execDetached(command.concat(["--", track.title || track.artist,
      Automation.escapeMarkup([track.artist, track.album].filter(Boolean).join(" · "))]))
  }

  // ---------------------------------------------------------- lock screen

  onSessionLockedChanged: {
    if (sessionLocked) {
      if (switches.pauseOnLock && music.playing && music.pause())
        lockPause = Automation.pausedByLock(music.player.dbusName, music.trackKey)
      emit("screen-locked")
      return
    }
    var playerName = music.running ? music.player.dbusName : ""
    if (switches.resumeOnUnlock && Automation.shouldResume(lockPause, playerName, music.trackKey, music.playing)) music.play()
    lockPause = null
    emit("screen-unlocked")
  }

  // ----------------------------------------------------------- audio output

  function describeOutput() {
    return audio.sink ? { name: String(audio.sink.name), headphones: audio.usesHeadphones } : null
  }

  // Three things can end the use of headphones: their output disappears, its
  // plug is pulled while the output stays, or sound moves off them on purpose.
  // Only the first two are a disconnect, so the output being left stays
  // remembered until it is clear which one happened.
  function outputMayHaveChanged() {
    var current = describeOutput()
    if (!output) {
      output = current
      return
    }
    if (current && current.name === output.name) {
      if (current.headphones === output.headphones) return
      var unplugged = output.headphones
      output = current
      if (unplugged) headphonesLost()
      else emit("headphones-connected")
      return
    }
    if (output.headphones && Automation.headphonesGone(output, audio.sinkNames, {})) {
      leaveOutput(true)
      return
    }
    if (outputLeaving) return
    outputLeaving = true
    audio.refreshDetails()
  }

  function leaveOutput(lost) {
    outputLeaving = false
    var wasOnHeadphones = output.headphones
    output = describeOutput()
    if (lost) headphonesLost()
    emit("audio-device-changed")
    if (output && output.headphones && !wasOnHeadphones) emit("headphones-connected")
  }

  function headphonesLost() {
    if (switches.pauseOnDisconnect && music.playing) music.pause()
    emit("headphones-disconnected")
  }

  // One change of output raises several of these, some of them while the
  // others are being handled. callLater makes one call of them, afterwards.
  Connections {
    target: root.audio
    function onSinkChanged() { Qt.callLater(root.outputMayHaveChanged) }
    function onSinkNamesChanged() { Qt.callLater(root.outputMayHaveChanged) }
    function onUsesHeadphonesChanged() { Qt.callLater(root.outputMayHaveChanged) }
    function onDetailsRead() {
      if (root.outputLeaving)
        root.leaveOutput(Automation.headphonesGone(root.output, root.audio.sinkNames, root.audio.details))
    }
  }

  // ----------------------------------------------------------------- theme

  WatchedFile {
    id: themeName
    path: Quickshell.env("HOME") + "/.local/state/omarchy/current/theme.name"
    property string announced: ""
    onTextChanged: {
      var name = text.trim()
      if (name === "" || name === announced) return
      var changed = announced !== ""
      announced = name
      if (changed) root.emit("theme-changed")
    }
  }

  Component.onCompleted: {
    outputMayHaveChanged()
    settle.restart()
  }
}
