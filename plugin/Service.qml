import QtQuick
import qs.Commons
import "services"
import "lib/Audio.js" as Audio
import "lib/Player.js" as Player

// The plugin's one long-lived object. It holds the state every bar widget
// shows, and answers the omarchy-qobuz command over the shell's IPC.
Item {
  id: root

  property var manifest: null

  readonly property alias config: configService
  readonly property alias music: musicService
  readonly property alias library: libraryService
  readonly property alias audio: audioService
  readonly property alias automations: automationService

  ConfigService { id: configService }

  MusicService {
    id: musicService
    casting: !!(libraryService.cast && libraryService.cast.selected)
    config: configService
  }

  LibraryService {
    id: libraryService
    music: musicService
  }

  AudioService {
    id: audioService
    config: configService
  }

  AutomationService {
    id: automationService
    config: configService
    music: musicService
    audio: audioService
  }

  // ------------------------------------------------------------------- IPC

  function success() {
    return JSON.stringify({ success: true })
  }

  function failure(code, message) {
    return JSON.stringify({ success: false, error: { code: code, message: message } })
  }

  function playerResult(done, action) {
    if (!musicService.running) return failure("PLAYER_NOT_RUNNING", "The Qobuz player is not running")
    return done ? success() : failure("NOT_SUPPORTED", "The player cannot " + action + " right now")
  }

  function statusData() {
    var track = musicService.track
    return {
      version: manifest ? manifest.version : "",
      status: musicService.starting && !musicService.running ? "starting" : musicService.status,
      player: {
        name: musicService.playerName,
        bus: musicService.running ? musicService.player.dbusName : "",
        installed: musicService.running || musicService.installed,
        command: configService.player.command
      },
      track: track ? {
        title: track.title,
        artist: track.artist,
        album: track.album,
        artUrl: track.artUrl,
        url: track.url,
        duration: track.duration,
        position: Math.round(musicService.position() * 1000) / 1000
      } : null,
      library: {
        connected: libraryService.available,
        scanning: libraryService.scanning,
        tracks: libraryService.index.tracks.length,
        queue: libraryService.queue.length,
        sound: libraryService.sound,
        cast: libraryService.cast ? {
          scanning: libraryService.cast.scanning,
          receivers: libraryService.cast.devices.length,
          available: libraryService.cast.devices.filter(d => d.online).length,
          selected: !!libraryService.cast.selected,
          loading: libraryService.cast.loading,
          error: libraryService.cast.error
        } : null,
        analyzing: libraryService.analyzing,
        gainDb: libraryService.gainDb,
        historyEnabled: libraryService.useHistory,
        personalizedMixes: libraryService.personalized,
        zbqPlaylists: libraryService.showPlaylists ? libraryService.playlists.length : null,
        zbqPlaylistCovers: libraryService.showPlaylists ? libraryService.playlists.filter(p => p.covers && p.covers.length).length : null
      },
      capabilities: {
        seek: musicService.canSeek,
        next: musicService.canGoNext,
        previous: musicService.canGoPrevious
      },
      audio: {
        output: audioService.sinkLabel,
        volume: audioService.hasVolume ? audioService.volume : null,
        muted: audioService.muted
      },
      configErrors: configService.errors
    }
  }

  ShellIpc {
    target: "omarchy-qobuz"

    function status(): string {
      return JSON.stringify({ success: true, data: root.statusData() })
    }

    function devices(): string {
      return JSON.stringify({ success: true, reading: audioService.readingDetails, data: audioService.outputs })
    }

    function launch(): string {
      musicService.launch()
      return root.success()
    }

    function play(): string { return root.playerResult(musicService.play(), "start playing") }
    function pause(): string { return root.playerResult(musicService.pause(), "pause") }
    function playPause(): string { return root.playerResult(musicService.playPause(), "start or pause") }
    function next(): string { return root.playerResult(musicService.next(), "skip to the next track") }
    function previous(): string { return root.playerResult(musicService.previous(), "go to the previous track") }

    function seek(target: string): string {
      var seek = Player.parseSeek(target)
      if (!seek) return root.failure("INVALID_ARGUMENT", "Not a position: " + target)
      return root.playerResult(seek.offset !== undefined ? musicService.seekBy(seek.offset) : musicService.seekTo(seek.position), "seek")
    }

    function volume(value: string): string {
      var percent = Audio.parseVolume(value, audioService.volume, configService.audio.volumeStep, configService.audio.maxVolume)
      if (percent === null) return root.failure("INVALID_ARGUMENT", "Not a volume: " + value)
      return audioService.setVolume(percent) ? root.success() : root.failure("NO_AUDIO_OUTPUT", "There is no audio output to control")
    }

    function mute(): string {
      return audioService.toggleMute() ? root.success() : root.failure("NO_AUDIO_OUTPUT", "There is no audio output to control")
    }

    function refresh(): string {
      musicService.checkInstalled()
      audioService.refreshDetails()
      return root.success()
    }
  }
}
