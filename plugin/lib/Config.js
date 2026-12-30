// Validates the user's config.json against the shipped defaults. The defaults
// themselves live only in config/config.json. Plain functions, so the unit
// tests load this file in Node.

function isPlainObject(value) {
  return !!value && typeof value === "object" && !Array.isArray(value)
}

// Each rule returns "" for a valid value, or what the value should have been.
function boolean(value) {
  return typeof value === "boolean" ? "" : "must be true or false"
}

function integerBetween(min, max) {
  return function(value) {
    return typeof value === "number" && Math.floor(value) === value && value >= min && value <= max
      ? "" : "must be a whole number from " + min + " to " + max
  }
}

function oneOf(options) {
  return function(value) {
    return options.indexOf(value) !== -1 ? "" : "must be one of: " + options.join(", ")
  }
}

function playerName(value) {
  return typeof value === "string" && /^[A-Za-z0-9_][A-Za-z0-9_.\- ]{0,127}$/.test(value)
    ? "" : "must be \"auto\" or a player's MPRIS name"
}

function command(value) {
  var valid = Array.isArray(value) && value.length > 0
    && value.every(function(part) { return typeof part === "string" && part !== "" && part.indexOf("\u0000") === -1 })
    && value[0].charAt(0) !== "-"
  return valid ? "" : "must be a list with the program first, then its arguments"
}

var RULES = {
  player: { name: playerName, command: command, autostart: boolean, zbqPlaylists: boolean },
  bar: {
    maxLength: integerBetween(10, 200),
    showWhenStopped: boolean,
    showArtist: boolean,
    showTitle: boolean,
    scrollAction: oneOf(["volume", "track", "none"])
  },
  panel: {
    width: integerBetween(300, 800),
    showAlbumArt: boolean,
    showAlbum: boolean,
    showAudioDevice: boolean,
    showAudioQuality: boolean
  },
  audio: { volumeStep: integerBetween(1, 25), maxVolume: integerBetween(10, 150) },
  automations: {
    pauseOnLock: boolean,
    resumeOnUnlock: boolean,
    pauseOnDisconnect: boolean,
    trackNotifications: boolean,
    listeningHistory: boolean,
    hooks: boolean
  },
  logging: { level: oneOf(["off", "warning", "info"]) }
}

// Returns the effective config and a list of readable problems. A missing
// value takes its default silently; an invalid one takes its default and is
// reported.
function merge(defaults, user) {
  var config = JSON.parse(JSON.stringify(defaults))
  var errors = []
  if (!isPlainObject(user)) return { config: config, errors: ["config.json must be a JSON object"] }

  for (var section in user) {
    if (!RULES.hasOwnProperty(section)) {
      errors.push(section + ": unknown section")
      continue
    }
    if (!isPlainObject(user[section])) {
      errors.push(section + ": must be an object")
      continue
    }
    for (var key in user[section]) {
      if (!RULES[section].hasOwnProperty(key)) {
        errors.push(section + "." + key + ": unknown setting")
        continue
      }
      var problem = RULES[section][key](user[section][key])
      if (problem) errors.push(section + "." + key + ": " + problem)
      else config[section][key] = user[section][key]
    }
  }
  return { config: config, errors: errors }
}

// An empty text means the user has no config file, which is not an error.
function parse(defaultsText, userText) {
  var defaults = JSON.parse(defaultsText)
  if (String(userText || "").trim() === "") return { config: defaults, errors: [] }
  var user
  try {
    user = JSON.parse(userText)
  } catch (error) {
    return { config: defaults, errors: ["config.json is not valid JSON: " + error.message] }
  }
  return merge(defaults, user)
}

if (typeof module !== "undefined") {
  module.exports = { RULES: RULES, merge: merge, parse: parse }
}
