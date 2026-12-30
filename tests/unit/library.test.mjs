import assert from "node:assert/strict"
import { createRequire } from "node:module"
import { test } from "node:test"

const Library = createRequire(import.meta.url)("../../plugin/lib/Library.js")

test("one to four playlist covers fill the thumbnail exactly, including odd widths", () => {
  for (const size of [44, 55]) {
    for (let count = 1; count <= 4; count++) {
      const pixels = Array(size * size).fill(0)
      for (let index = 0; index < count; index++) {
        const { x, y, width, height } = Library.coverTile(size, count, index)
        assert.ok(width > 0 && height > 0 && x + width <= size && y + height <= size)
        for (let row = y; row < y + height; row++)
          for (let col = x; col < x + width; col++) pixels[row * size + col]++
      }
      assert.ok(pixels.every(value => value === 1))
    }
  }
})

const song = (id, fields = {}) => ({
  id, title: id, artist: "Sol", album: "Åter", albumArtist: "Nord", year: "2025",
  cover: "", number: 0, disc: 0, seconds: 60, ...fields
})

test("groups compilations by album artist, separates namesakes and orders discs before tracks", () => {
  const index = Library.catalog([
    song("c", { disc: 2, number: 1 }),
    song("b", { artist: "Måne", disc: 1, number: 2, cover: "file:///cover.png" }),
    song("a", { number: 1 }), song("d", { albumArtist: "Syd" })
  ])
  assert.equal(index.albums.length, 2)
  const album = index.byAlbum[index.byId.c.key]
  assert.deepEqual(album.tracks.map(t => t.id), ["a", "b", "c"])
  assert.equal(album.seconds, 180)
  assert.equal(album.cover, "file:///cover.png")
  assert.equal(album.artist, "Nord")
})

test("untagged files stay grouped by folder with natural title ordering", () => {
  const local = { album: "", albumArtist: "", directory: "Demo", folder: "1" }
  const index = Library.catalog([
    song("10", local), song("2", local), song("3", { ...local, folder: "2" })
  ])
  assert.equal(index.albums.length, 2)
  assert.equal(index.byAlbum["1"].title, "Demo")
  assert.deepEqual(index.byAlbum["1"].tracks.map(t => t.title), ["2", "10"])
})

test("searches across fields and keeps all tracks when opening a matching album", () => {
  const index = Library.catalog([song("Blå timmen"), song("Nästa")])
  const result = Library.search(index, "  ATER  sol BLa  nord ")
  assert.deepEqual(result.tracks.map(t => t.id), ["Blå timmen"])
  assert.equal(result.albums[0].tracks.length, 2)
  assert.equal(Library.search(index, "  "), index)
  assert.equal(Library.search(index, "zzz").albums.length, 0)
})

test("queue order and positions survive duplicates and unavailable files", () => {
  const index = Library.catalog([song("z"), song("a")])
  const queue = Library.queue(index, ["z", "z", "gone", "a"])
  assert.deepEqual(queue.map(t => t.id), ["z", "z", "gone", "a"])
  assert.equal(queue[2].missing, true)
})

test("matches playlist titles by words without changing their text", () => {
  const list = { title: "Långa nätters färd", search: Library.fold("Långa nätters färd") }
  assert.deepEqual(Library.filterByTitle([list], " fard LANGA "), [list])
  assert.deepEqual(Library.filterByTitle([list], "zzz"), [])
})

test("mix rows keep the original position, source, full ID and rank after filtering", () => {
  const clean = text => text.replace(/\n/g, "")
  const id = "9223372036854775807"
  const [mix] = Library.mixRows([{ id: "4", title: "Ljus\n", tracks: [
    { id: "15", title: "Ljus", source: "4", position: 72 },
    { id, title: "Gry\nning", source: "3", position: 2 }
  ] }], clean)
  assert.equal(mix.title, "Ljus")
  const [track] = Library.filterByTitle(mix.tracks, "Gryning 92233")
  assert.equal(track.rank, 2)
  assert.equal(track.id, id)
  assert.equal(track.source, "3")
  assert.equal(track.position, 2)
})

test("mix search includes a cleaned name and artist from listening history", () => {
  const [mix] = Library.mixRows([{ id: "1", title: "Test", tracks: [
    { id: "2", title: "List", source: "1", position: 11, trackTitle: "Ö\nver", artist: "Blå" }
  ] }], s => s.replace(/\n/g, ""))
  assert.equal(Library.filterByTitle(mix.tracks, "over bla")[0].trackTitle, "Över")
})
