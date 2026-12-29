#!/bin/bash

# Checks an installation and says how to fix what is wrong. Only reads. Prints
# no account details; there are none in this project to print.

set -uo pipefail

# shellcheck source=scripts/common.sh
source "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/common.sh"

errors=0
warnings=0
ok() { printf '[OK]    %s\n' "$1"; }
note() { printf '[WARN]  %s\n        Fix: %s\n' "$1" "$2"; (( ++warnings )); }
error() { printf '[ERROR] %s\n        Fix: %s\n' "$1" "$2"; (( ++errors )); }

check_shell() {
  if ! command -v omarchy-shell >/dev/null; then
    error "Omarchy 4 was not found" "install Omarchy-Qobuz on an Omarchy 4 desktop"
    return
  fi
  ok "Omarchy $(omarchy version 2>/dev/null)"
  if omarchy-shell shell ping >/dev/null 2>&1; then
    ok "The Omarchy shell is running"
  else
    error "The Omarchy shell is not running" "omarchy restart shell"
  fi
}

check_tools() {
  local pair
  for pair in jq:jq pactl:libpulse python3:python notify-send:libnotify; do
    command -v "${pair%%:*}" >/dev/null ||
      error "${pair%%:*} is missing" "omarchy pkg add ${pair#*:}"
  done
}

check_plugin() {
  local problem
  if [[ ! -d $PLUGIN_DIR ]]; then
    error "The plugin is not installed" "run ./install.sh from a checkout of the project"
    return
  fi
  if problem=$(omarchy plugin validate "$PLUGIN_DIR" 2>&1); then
    ok "The plugin's files are complete"
  else
    error "The plugin's files are damaged: $problem" "git -C '$PLUGIN_DIR' status"
  fi
  if runs_old_code; then
    note "The shell still runs the version from before the last update" "omarchy restart shell"
  fi
  if plugin_on_bar; then
    ok "The widget is on the bar"
  else
    error "The widget is not on the bar" "omarchy plugin enable $PLUGIN_ID --after omarchy.workspaces"
  fi
}

check_service() {
  status=$(omarchy-shell omarchy-qobuz status 2>/dev/null)
  if ! jq -e .success <<<"$status" >/dev/null 2>&1; then
    error "The plugin does not answer" "omarchy-qobuz restart, then look for errors in: qs log -p \"\$OMARCHY_PATH/shell\""
    return
  fi
  ok "The plugin answers"
  check_player
  check_output
}

check_player() {
  local command
  if [[ $(jq -r .data.player.bus <<<"$status") != "" ]]; then
    ok "Player: $(jq -r '.data.player.name + " is " + .data.status' <<<"$status")"
    return
  fi
  command=$(jq -r '.data.player.command[0]' <<<"$status")
  if command -v -- "$command" >/dev/null; then
    ok "Player: $command is installed but not running"
  else
    note "Player: the command '$command' was not found" "run scripts/get-zbq.sh, or set player.command in $CONFIG_DIR/config.json"
  fi
}

check_output() {
  local output
  output=$(jq -r .data.audio.output <<<"$status")
  if [[ -n $output ]]; then
    ok "Audio output: $output"
  else
    error "There is no audio output" "check that a device is connected: omarchy-shell shell toggle omarchy.audio"
  fi
}

check_audio_server() {
  if pactl info >/dev/null 2>&1; then
    ok "PipeWire answers"
  else
    error "PipeWire does not answer" "systemctl --user restart pipewire pipewire-pulse wireplumber"
  fi
}

check_config() {
  local file=$CONFIG_DIR/config.json problems
  if [[ ! -e $file ]]; then
    ok "Configuration: none, using the defaults"
    return
  fi
  problems=$(jq -r '.data.configErrors[]?' <<<"$status" 2>/dev/null)
  if [[ -z $problems ]] && jq empty "$file" 2>/dev/null; then
    ok "Configuration: valid"
  else
    note "Configuration: ${problems:-not valid JSON}" "edit $file; docs/configuration.md lists every setting"
  fi
}

check_command() {
  if [[ $(readlink "$CLI_LINK" 2>/dev/null) != "$CLI_TARGET" ]]; then
    note "The omarchy-qobuz command is not linked in ~/.local/bin" "run ./install.sh again"
  elif [[ :$PATH: != *":$HOME/.local/bin:"* ]]; then
    note "$HOME/.local/bin is not on your PATH" "add it to PATH in ~/.bashrc"
  else
    ok "The omarchy-qobuz command is on your PATH"
  fi
}

status=""
check_shell
check_tools
check_plugin
check_service
check_audio_server
check_config
check_command

printf '\n%d errors, %d warnings\n' "$errors" "$warnings"
(( errors == 0 ))
