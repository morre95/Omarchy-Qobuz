// Album identity is independent of the current search. A hit on one song
// should still open the whole record, including the other discs.
function fold(value) {
  return String(value || "").toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "")
}

function compare(a, b) {
  return a < b ? -1 : a > b ? 1 : 0
}

function titleOrder(a, b) {
  return compare(a.sortTitle, b.sortTitle) || compare(a.artist, b.artist)
}

function catalog(rows) {
  var byId = Object.create(null)
  var byAlbum = Object.create(null)
  var albums = []
  var tracks = []
  rows.forEach(function(row) {
    var artist = row.albumArtist || row.artist
    var key = row.album ? JSON.stringify([artist.toLowerCase(), row.album.toLowerCase()]) : row.folder
    var album = byAlbum[key]
    if (!album) {
      var title = row.album || row.directory
      album = { key: key, title: title, sortTitle: fold(title), artist: artist, cover: "", year: "", seconds: 0, tracks: [] }
      albums.push(album)
      byAlbum[key] = album
    }
    var song = Object.assign({}, row, {
      key: key,
      sortTitle: fold(row.title).replace(/\d+/g, function(n) { return n.padStart(10, "0") }),
      search: fold([row.title, row.artist, row.albumArtist, album.title, row.year].join(" "))
    })
    byId[row.id] = song
    tracks.push(song)
    album.cover = album.cover || row.cover
    album.year = album.year || row.year
    album.seconds += row.seconds
    album.tracks.push(song)
  })
  albums.forEach(function(album) {
    album.tracks.sort(function(a, b) { return (a.disc || 1) - (b.disc || 1) || a.number - b.number || titleOrder(a, b) })
  })
  return { byId: byId, byAlbum: byAlbum, albums: albums.sort(titleOrder), tracks: tracks.sort(titleOrder) }
}

function search(index, query) {
  var words = fold(query).trim().split(/\s+/)
  if (!words[0]) return index
  var hits = Object.create(null)
  var tracks = index.tracks.filter(function(track) {
    if (!words.every(function(word) { return track.search.indexOf(word) !== -1 })) return false
    hits[track.key] = true
    return true
  })
  return { tracks: tracks, albums: index.albums.filter(function(album) { return hits[album.key] }) }
}

// Snapshot IDs stay strings, including those too large for a JS integer.
// Keep source position and mix order separate even after filtering.
function mixRows(mixes, clean) {
  function row(item, index) {
    var title = clean(item.title)
    var trackTitle = clean(item.trackTitle || "")
    var artist = clean(item.artist || "")
    return Object.assign({}, item, { title: title, trackTitle: trackTitle, artist: artist, rank: index + 1,
      search: fold([title, trackTitle, artist, item.id, item.position || ""].join(" ")) })
  }
  return mixes.map(function(mix, index) {
    return Object.assign(row(mix, index), { tracks: mix.tracks.map(row) })
  })
}

function filterByTitle(lists, query) {
  var words = fold(query).trim().split(/\s+/)
  if (!words[0]) return lists
  return lists.filter(function(list) {
    return words.every(function(word) { return list.search.indexOf(word) !== -1 })
  })
}

// Use the full square even with an odd number of covers or pixels.
function coverTile(size, count, index) {
  var half = Math.floor(size / 2)
  var right = count === 3 ? index > 0 : index % 2 === 1
  var split = count === 4 || (count === 3 && right)
  var bottom = split && index >= 2
  return {
    x: right ? half : 0, y: bottom ? half : 0,
    width: count === 1 ? size : right ? size - half : half,
    height: !split ? size : bottom ? size - half : half
  }
}

// Never filter out unresolved IDs. Row indices are addresses on the worker,
// including duplicates and files that disappeared on a later scan.
function queue(index, ids) {
  return ids.map(function(id) { return index.byId[id] || { id: id, missing: true } })
}

if (typeof module !== "undefined") module.exports = { fold: fold, mixRows: mixRows, filterByTitle: filterByTitle, catalog: catalog, search: search, queue: queue, coverTile: coverTile }
