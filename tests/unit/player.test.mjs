import assert from "node:assert/strict"
import { createRequire } from "node:module"
import { describe, test } from "node:test"

const Player = createRequire(import.meta.url)("../../plugin/lib/Player.js")

const mpris = (bus, identity = "", desktopEntry = "") =>
  ({ dbusName: "org.mpris.MediaPlayer2." + bus, identity, desktopEntry })
const zbq = mpris("lol.zbq.ZBQ", "ZBQ", "lol.zbq.ZBQ")
const qbz = mpris("com.blitzfc.qbz", "QBZ", "com.blitzfc.qbz")

describe("findPlayer", () => {
  const others = [
    mpris("firefox.instance_1_23", "Mozilla Firefox", "firefox"),
    mpris("chromium.instance77", "Chromium", "chromium"),
    mpris("spotify", "Spotify", "spotify"),
    mpris("vlc", "VLC media player", "vlc"),
    mpris("chromium.instance5", "Qobuz — ZBQ fan page", "chromium")
  ]

  test("never picks another player", () => {
    assert.equal(Player.findPlayer(others, "auto"), null)
  })

  test("finds the Qobuz player among others", () => {
    assert.equal(Player.findPlayer([...others, zbq], "auto"), zbq)
  })

  test("prefers ZBQ when several Qobuz players run", () => {
    assert.equal(Player.findPlayer([qbz, zbq], "auto"), zbq)
  })

  test("finds the native player without changing the existing default", () => {
    const native = mpris("OmarchyQobuz")
    assert.equal(Player.findPlayer([...others, native], "auto"), native)
    assert.equal(Player.findPlayer([native, zbq], "auto"), zbq)
    assert.equal(Player.findPlayer([native, zbq], "OmarchyQobuz"), native)
    assert.equal(Player.findPlayer([mpris("OmarchyQobuzFake")], "auto"), null)
  })

  test("accepts a second instance of a known player", () => {
    const second = mpris("lol.zbq.ZBQ.instance42")
    assert.equal(Player.findPlayer([second], "auto"), second)
  })

  test("does not match a name that only starts the same", () => {
    assert.equal(Player.findPlayer([mpris("qbzfake"), mpris("lol.zbq.ZBQX")], "auto"), null)
  })

  test("finds a configured player by bus name, identity or desktop entry", () => {
    const qobine = mpris("qobine", "Qobine Player", "org.qobine")
    for (const name of ["qobine", "Qobine Player", "ORG.QOBINE"])
      assert.equal(Player.findPlayer([zbq, qobine], name), qobine)
  })

  test("does not fall back to another player when the configured one is missing", () => {
    assert.equal(Player.findPlayer([zbq], "qobine"), null)
  })

  test("survives an empty list", () => {
    assert.equal(Player.findPlayer([], "auto"), null)
    assert.equal(Player.findPlayer(null, "auto"), null)
  })
})

describe("cleanText", () => {
  test("flattens control characters and line breaks", () => {
    assert.equal(Player.cleanText("a\nb\u0000c\u001b[31md\u2028e"), "a b c [31md e")
  })

  test("drops bidirectional overrides", () => {
    assert.equal(Player.cleanText("abc\u202Edef\u2066"), "abcdef")
  })

  test("keeps markup as literal text", () => {
    assert.equal(Player.cleanText("<b>Tom & Jerry</b>"), "<b>Tom & Jerry</b>")
  })

  test("turns a missing value into an empty string", () => {
    assert.equal(Player.cleanText(undefined), "")
  })
})

describe("barLabel", () => {
  const track = { artist: "Miles Davis", title: "So What" }
  const options = { showArtist: true, showTitle: true, maxLength: 45 }

  test("joins artist and title", () => {
    assert.equal(Player.barLabel(track, options), "Miles Davis — So What")
  })

  test("leaves out what is missing or switched off", () => {
    assert.equal(Player.barLabel({ artist: "", title: "So What" }, options), "So What")
    assert.equal(Player.barLabel(track, { ...options, showArtist: false }), "So What")
    assert.equal(Player.barLabel(track, { ...options, showArtist: false, showTitle: false }), "")
  })

  test("clips to the maximum length, ellipsis included", () => {
    const label = Player.barLabel(track, { ...options, maxLength: 12 })
    assert.equal(label, "Miles Davis…")
  })

  test("never cuts an emoji in half", () => {
    assert.equal(Player.clip("🎵🎶🎷🎸", 3), "🎵🎶…")
  })
})

test("formatTime writes hours only when there are any", () => {
  assert.deepEqual([0, 65.9, 3600, 3725, -4, NaN].map(Player.formatTime), ["0:00", "1:05", "1:00:00", "1:02:05", "0:00", "0:00"])
})

test("safeArtUrl accepts local files and HTTPS only", () => {
  assert.equal(Player.safeArtUrl("file:///home/me/cover.jpg"), "file:///home/me/cover.jpg")
  assert.equal(Player.safeArtUrl("https://static.qobuz.com/a.jpg"), "https://static.qobuz.com/a.jpg")
  for (const url of ["http://example.com/a.jpg", "file://server/a.jpg", "data:image/png;base64,AA", "qrc:/a.png", "image://icon/x", "/etc/passwd", null])
    assert.equal(Player.safeArtUrl(url), "")
})

test("safeTrackUrl accepts Qobuz links only", () => {
  assert.equal(Player.safeTrackUrl("https://open.qobuz.com/track/1"), "https://open.qobuz.com/track/1")
  for (const url of ["https://qobuz.com.evil.example/x", "https://evilqobuz.com/x", "javascript:alert(1)"])
    assert.equal(Player.safeTrackUrl(url), "")
})

describe("trackKey", () => {
  const track = { title: "So What", artist: "Miles Davis", album: "Kind of Blue", url: "", duration: 545.2, artUrl: "" }

  test("ignores a cover that arrives late", () => {
    assert.equal(Player.trackKey(track), Player.trackKey({ ...track, artUrl: "file:///a.jpg" }))
  })

  test("differs between tracks and is empty without one", () => {
    assert.notEqual(Player.trackKey(track), Player.trackKey({ ...track, title: "Blue in Green" }))
    assert.equal(Player.trackKey(null), "")
  })
})

test("parseSeek reads positions, clocks and offsets", () => {
  assert.deepEqual(Player.parseSeek("30"), { position: 30 })
  assert.deepEqual(Player.parseSeek("1:30"), { position: 90 })
  assert.deepEqual(Player.parseSeek("1:02:03"), { position: 3723 })
  assert.deepEqual(Player.parseSeek("+10"), { offset: 10 })
  assert.deepEqual(Player.parseSeek("-10"), { offset: -10 })
  for (const text of ["", "abc", "1:75", "1.5", "--3", "1;ls", "99999999"]) assert.equal(Player.parseSeek(text), null)
})

test("dropsSeeks knows that ZBQ only seeks in local files", () => {
  const streamed = { url: "https://open.qobuz.com/track/1" }
  assert.equal(Player.dropsSeeks(zbq, streamed), true)
  assert.equal(Player.dropsSeeks(zbq, { url: "" }), false)
  assert.equal(Player.dropsSeeks(qbz, streamed), false)
})

describe("positionCorrection", () => {
  test("follows a jump in either direction", () => {
    assert.equal(Player.positionCorrection("x 90000000\n", 30), 60)
    assert.equal(Player.positionCorrection("x 5000000\n", 30), -25)
  })

  test("leaves rounding and unreadable answers alone", () => {
    assert.equal(Player.positionCorrection("x 29000000\n", 30.4), 0)
    for (const output of ["", "s \"x\"", "x -1"]) assert.equal(Player.positionCorrection(output, 30), 0)
  })
})

test("native library actions belong only to the exact player and library command", () => {
  assert.ok(Player.isNative(mpris("OmarchyQobuz")))
  assert.ok(!Player.isNative(mpris("OmarchyQobuz.instance2")))
  assert.ok(!Player.isNative(zbq))
  assert.ok(!Player.isNative(null))
  assert.ok(Player.launchesLibrary(["/home/user/bin/omarchy-qobuz-player", "--library", "Music"]))
  assert.ok(!Player.launchesLibrary(["zbq", "--library"]))
  assert.ok(!Player.launchesLibrary(["omarchy-qobuz-player", "record.flac"]))
})

test("linked ZBQ controls follow playback while the native player is idle", () => {
  const local = { ...mpris("OmarchyQobuz"), playbackState: "Stopped" }
  const remote = { ...zbq, playbackState: "Stopped" }
  const select = () => Player.playlistTransport([remote, local], local, "Playing", "Stopped")
  assert.equal(select(), local)
  remote.playbackState = "Playing"
  assert.equal(select(), remote)
  remote.playbackState = "Paused"
  assert.equal(select(), remote)
  local.playbackState = "Playing"
  assert.equal(select(), local)
  assert.equal(Player.playlistTransport([remote], null, "Playing", "Stopped"), null)
})

test("only positive playlist IDs become ZBQ launcher links", () => {
  assert.equal(Player.playlistUrl("567"), "https://open.qobuz.com/playlist/567")
  for (const id of ["", "0", "1/2", "7?x=3", "7;cmd", "../file", "not-a-number"])
    assert.equal(Player.playlistUrl(id), "")
})
