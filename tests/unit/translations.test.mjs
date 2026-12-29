import assert from "node:assert/strict"
import { readdirSync, readFileSync } from "node:fs"
import { test } from "node:test"

const directory = new URL("../../plugin/i18n/", import.meta.url)
const read = name => JSON.parse(readFileSync(new URL(name, directory), "utf8"))
const placeholders = text => (text.match(/%\d/g) || []).sort()

for (const name of readdirSync(directory)) {
  test(`${name} translates every string`, () => {
    const english = read("en.json")
    const strings = read(name)
    assert.deepEqual(Object.keys(strings), Object.keys(english))
    for (const key of Object.keys(english)) assert.deepEqual(placeholders(strings[key]), placeholders(english[key]), key)
  })
}
