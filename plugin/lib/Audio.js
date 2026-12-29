// Describes PipeWire outputs. Plain functions, so the unit tests load this
// file in Node.

function clampPercent(percent, maximum) {
  return Math.max(0, Math.min(maximum, Math.round(percent)))
}

// "up", "down", "+3", "-3" or "50", as a percentage; null for anything else.
function parseVolume(text, current, step, maximum) {
  var value = String(text || "")
  if (value === "up") return clampPercent(current + step, maximum)
  if (value === "down") return clampPercent(current - step, maximum)
  if (/^[+-]\d{1,3}$/.test(value)) return clampPercent(current + Number(value), maximum)
  if (/^\d{1,3}$/.test(value)) return clampPercent(Number(value), maximum)
  return null
}

// What `pactl --format=json list sinks` knows and Quickshell does not: whether
// anything is plugged in, how the device is connected, and the format PipeWire
// has negotiated with it. Keyed by sink name.
function parseSinks(text) {
  var sinks
  try {
    sinks = JSON.parse(text)
  } catch (error) {
    return {}
  }
  var details = {}
  if (!Array.isArray(sinks)) return details
  for (var i = 0; i < sinks.length; i++) {
    var sink = sinks[i]
    if (!sink || typeof sink.name !== "string") continue
    var ports = Array.isArray(sink.ports) ? sink.ports : []
    var properties = sink.properties || {}
    var specification = /^(\S+) (\d+)ch (\d+)Hz$/.exec(String(sink.sample_specification || ""))
    details[sink.name] = {
      available: ports.length === 0 || ports.some(function(port) { return port.availability !== "not available" }),
      running: sink.state === "RUNNING",
      format: specification ? specification[1] : "",
      channels: specification ? Number(specification[2]) : 0,
      rate: specification ? Number(specification[3]) : 0,
      connection: properties["device.bus"] === "usb" ? "usb"
        : properties["device.api"] === "bluez5" || properties["device.bus"] === "bluetooth" ? "bluetooth"
        : properties["device.bus"] === "pci" ? "internal" : ""
    }
  }
  return details
}

// The rate the output runs at right now. It is what PipeWire sends the device,
// not what the music was recorded in, and it means nothing while the device is
// asleep.
function rateLabel(details) {
  if (!details || !details.running || !details.rate) return ""
  return String(details.rate / 1000) + " kHz"
}

function outputLabel(node, port) {
  var label = String(node.nickname || node.description || node.name || "")
    .replace(/^built-?in audio\s+/i, "")
    .replace(/\s+Output$/i, "")
    .trim()
  if (port && port.label && label.toLowerCase().indexOf(port.label.toLowerCase()) === -1)
    return label + " · " + port.label
  return label
}

function isHeadphones(node, port) {
  if (!node) return false
  if (port && port.headphones !== undefined) return port.headphones
  return /headphone|headset|earbud|earphone|airpod/i.test([node.name, node.description, node.nickname].join(" "))
}

function outputGlyph(node, port, connection) {
  if (isHeadphones(node, port)) return "󰋋"
  if (connection === "bluetooth") return "󰂯"
  if (/hdmi|displayport/i.test([node.name, node.description].join(" "))) return "󰍹"
  return "󰓃"
}

function volumeGlyph(percent, muted) {
  if (muted || percent === 0) return "󰝟"
  if (percent < 34) return "󰕿"
  if (percent < 67) return "󰖀"
  return "󰕾"
}

if (typeof module !== "undefined") {
  module.exports = {
    clampPercent: clampPercent,
    parseVolume: parseVolume,
    parseSinks: parseSinks,
    rateLabel: rateLabel,
    outputLabel: outputLabel,
    isHeadphones: isHeadphones,
    outputGlyph: outputGlyph,
    volumeGlyph: volumeGlyph
  }
}
