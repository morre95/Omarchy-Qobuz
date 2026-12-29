import assert from "node:assert/strict"
import { createRequire } from "node:module"
import { describe, test } from "node:test"

const Automation = createRequire(import.meta.url)("../../plugin/lib/Automation.js")
const track = { title: "So What", artist: "Miles Davis", duration: 200 }
const other = { title: "Blue in Green", artist: "Miles Davis", duration: 300 }

describe("advanceSession", () => {
  // Runs the steps [key, track, playing, now] and returns the last result.
  const run = steps => steps.reduce(
    (state, step) => Automation.advanceSession(state.session, ...step),
    { session: Automation.emptySession(), finished: null })

  test("counts only the time spent playing", () => {
    const { finished } = run([
      ["a", track, true, 1000],
      ["a", track, false, 41000],
      ["a", track, true, 500000],
      ["b", other, true, 520000]
    ])
    assert.equal(finished.playedMs, 60000)
    assert.equal(finished.startedAt, 1000)
    assert.equal(finished.track, track)
  })

  test("finishes the last track when the player quits", () => {
    assert.equal(run([["a", track, true, 1000], ["", null, false, 61000]]).finished.playedMs, 60000)
  })

  test("never claims more than the length of the track", () => {
    assert.equal(run([["a", track, true, 1000], ["b", other, true, 9000000]]).finished.playedMs, 200000)
  })

  test("finishes nothing when the first track starts", () => {
    assert.equal(run([["a", track, true, 1000]]).finished, null)
  })
})

test("wasListenedTo needs half a minute, or half of a short track", () => {
  const listened = (duration, playedMs) => Automation.wasListenedTo({ track: { duration }, playedMs })
  assert.equal(listened(200, 29000), false)
  assert.equal(listened(200, 30000), true)
  assert.equal(listened(20, 10000), true)
  assert.equal(listened(0, 30000), true)
  assert.equal(Automation.wasListenedTo(null), false)
})

describe("shouldResume", () => {
  const paused = Automation.pausedByLock("zbq", "a")

  test("resumes the same track in the same player", () => {
    assert.equal(Automation.shouldResume(paused, "zbq", "a", false), true)
  })

  test("leaves everything else alone", () => {
    assert.equal(Automation.shouldResume(null, "zbq", "a", false), false)
    assert.equal(Automation.shouldResume(paused, "zbq", "b", false), false)
    assert.equal(Automation.shouldResume(paused, "", "", false), false)
    assert.equal(Automation.shouldResume(paused, "zbq", "a", true), false)
  })
})

describe("headphonesGone", () => {
  const headphones = { name: "bluez_output.x", headphones: true }

  test("is true when the output disappears or is unplugged", () => {
    assert.equal(Automation.headphonesGone(headphones, ["alsa_output.y"], {}), true)
    assert.equal(Automation.headphonesGone(headphones, ["bluez_output.x"], { "bluez_output.x": { available: false } }), true)
  })

  test("is false when they are still connected", () => {
    assert.equal(Automation.headphonesGone(headphones, ["bluez_output.x", "alsa_output.y"], {}), false)
  })

  test("is false for speakers", () => {
    assert.equal(Automation.headphonesGone({ name: "alsa_output.y", headphones: false }, [], {}), false)
  })
})

test("hookEnvironment passes data as plain values", () => {
  assert.deepEqual(Automation.hookEnvironment("track-changed", { title: "$(reboot)\u0000", album: undefined, duration: 5 }), {
    OMARCHY_QOBUZ_EVENT: "track-changed",
    OMARCHY_QOBUZ_TITLE: "$(reboot)",
    OMARCHY_QOBUZ_ALBUM: "",
    OMARCHY_QOBUZ_DURATION: "5"
  })
})

test("escapeMarkup neutralizes tags", () => {
  assert.equal(Automation.escapeMarkup("<b>A & B</b>"), "&lt;b&gt;A &amp; B&lt;/b&gt;")
})
