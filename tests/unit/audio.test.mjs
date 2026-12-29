import assert from "node:assert/strict"
import { createRequire } from "node:module"
import { describe, test } from "node:test"

const Audio = createRequire(import.meta.url)("../../plugin/lib/Audio.js")

describe("parseVolume", () => {
  const parse = text => Audio.parseVolume(text, 50, 5, 100)

  test("steps, offsets and sets", () => {
    assert.deepEqual(["up", "down", "+20", "-20", "30"].map(parse), [55, 45, 70, 30, 30])
  })

  test("stays between zero and the maximum", () => {
    assert.deepEqual(["+90", "-90", "250"].map(parse), [100, 0, 100])
    assert.equal(Audio.parseVolume("up", 100, 5, 100), 100)
  })

  test("rejects anything else", () => {
    for (const text of ["", "loud", "5.5", "50%", "++5", "1000"]) assert.equal(parse(text), null)
  })
})

describe("parseSinks", () => {
  const sink = overrides => ({
    name: "alsa_output.test", state: "RUNNING", sample_specification: "s24le 2ch 96000Hz", ports: [], properties: {}, ...overrides
  })
  const parseOne = overrides => Audio.parseSinks(JSON.stringify([sink(overrides)]))["alsa_output.test"]

  test("reads the negotiated format", () => {
    const { rate, channels, format } = parseOne({})
    assert.deepEqual({ rate, channels, format }, { rate: 96000, channels: 2, format: "s24le" })
  })

  test("tells connections apart", () => {
    assert.equal(parseOne({ properties: { "device.bus": "usb" } }).connection, "usb")
    assert.equal(parseOne({ properties: { "device.api": "bluez5" } }).connection, "bluetooth")
    assert.equal(parseOne({ properties: { "device.bus": "pci" } }).connection, "internal")
    assert.equal(parseOne({}).connection, "")
  })

  test("is available unless every port is unplugged", () => {
    assert.equal(parseOne({ ports: [{ availability: "not available" }] }).available, false)
    assert.equal(parseOne({ ports: [{ availability: "not available" }, { availability: "available" }] }).available, true)
    assert.equal(parseOne({ ports: [{ availability: "availability unknown" }] }).available, true)
  })

  test("survives output that is not a sink list", () => {
    assert.deepEqual(Audio.parseSinks("Connection failure"), {})
    assert.deepEqual(Audio.parseSinks('{"a":1}'), {})
  })
})

test("rateLabel is shown only for a running output", () => {
  assert.equal(Audio.rateLabel({ running: true, rate: 44100 }), "44.1 kHz")
  assert.equal(Audio.rateLabel({ running: false, rate: 44100 }), "")
  assert.equal(Audio.rateLabel(undefined), "")
})

test("isHeadphones trusts the port over the name", () => {
  assert.equal(Audio.isHeadphones({ name: "Headphones" }, { headphones: false }), false)
  assert.equal(Audio.isHeadphones({ name: "x", description: "WH-1000 Headset" }, null), true)
  assert.equal(Audio.isHeadphones(null, null), false)
})
