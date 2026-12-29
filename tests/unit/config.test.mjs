import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { createRequire } from "node:module"
import { describe, test } from "node:test"

const Config = createRequire(import.meta.url)("../../plugin/lib/Config.js")
const defaultsText = readFileSync(new URL("../../config/config.json", import.meta.url), "utf8")
const defaults = JSON.parse(defaultsText)

describe("shipped defaults", () => {
  test("are valid under their own rules", () => {
    assert.deepEqual(Config.merge(defaults, defaults), { config: defaults, errors: [] })
  })

  test("have a value for every rule", () => {
    for (const [section, rules] of Object.entries(Config.RULES))
      assert.deepEqual(Object.keys(defaults[section]).sort(), Object.keys(rules).sort())
  })

  test("leave every automation off", () => {
    assert.ok(Object.values(defaults.automations).every(value => value === false))
  })
})

describe("parse", () => {
  test("uses the defaults when there is no user file", () => {
    assert.deepEqual(Config.parse(defaultsText, ""), { config: defaults, errors: [] })
  })

  test("reports broken JSON and falls back to the defaults", () => {
    const { config, errors } = Config.parse(defaultsText, "{ nope")
    assert.deepEqual(config, defaults)
    assert.match(errors[0], /not valid JSON/)
  })

  test("keeps the defaults for settings the user leaves out", () => {
    const { config, errors } = Config.parse(defaultsText, '{"bar": {"maxLength": 20}}')
    assert.equal(config.bar.maxLength, 20)
    assert.equal(config.bar.showArtist, defaults.bar.showArtist)
    assert.deepEqual(errors, [])
  })

  test("rejects a document that is not an object", () => {
    assert.equal(Config.parse(defaultsText, "[1]").errors.length, 1)
  })
})

describe("merge", () => {
  const invalid = [
    ["bar", "maxLength", 5],
    ["bar", "maxLength", "45"],
    ["bar", "scrollAction", "explode"],
    ["panel", "showAlbum", "yes"],
    ["audio", "maxVolume", 500],
    ["player", "command", "zbq --flag"],
    ["player", "command", []],
    ["player", "command", ["--flag"]],
    ["player", "name", "../evil"],
    ["automations", "hooks", 1]
  ]
  for (const [section, key, value] of invalid) {
    test(`rejects ${section}.${key} = ${JSON.stringify(value)}`, () => {
      const { config, errors } = Config.merge(defaults, { [section]: { [key]: value } })
      assert.deepEqual(config[section][key], defaults[section][key])
      assert.equal(errors.length, 1)
      assert.ok(errors[0].startsWith(`${section}.${key}: `))
    })
  }

  test("reports unknown sections and settings", () => {
    const { errors } = Config.merge(defaults, { waybar: {}, bar: { colour: "red" } })
    assert.deepEqual(errors, ["waybar: unknown section", "bar.colour: unknown setting"])
  })

  test("does not change the defaults it was given", () => {
    const copy = structuredClone(defaults)
    Config.merge(copy, { bar: { maxLength: 11 } })
    assert.deepEqual(copy, defaults)
  })
})
