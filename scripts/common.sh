# shellcheck shell=bash
# Shared by install.sh, uninstall.sh, update.sh and scripts/doctor.sh.
# shellcheck disable=SC2034 # the scripts that source this use the variables

readonly PLUGIN_ID=morre95.qobuz
readonly CONFIG_HOME=${XDG_CONFIG_HOME:-$HOME/.config}
readonly STATE_HOME=${XDG_STATE_HOME:-$HOME/.local/state}
readonly CONFIG_DIR=$CONFIG_HOME/omarchy-qobuz
readonly STATE_DIR=$STATE_HOME/omarchy-qobuz
readonly INSTALL_RECORD=$STATE_DIR/install.json

# Omarchy and Hyprland read these from ~/.config whatever XDG_CONFIG_HOME says.
readonly PLUGIN_DIR=$HOME/.config/omarchy/plugins/$PLUGIN_ID
readonly SHELL_CONFIG=$HOME/.config/omarchy/shell.json
readonly HYPR_CONFIG=$HOME/.config/hypr/hyprland.lua
readonly HYPR_BINDING=$HOME/.config/hypr/omarchy-qobuz.lua
readonly HYPR_REQUIRE='require("hypr.omarchy-qobuz") -- added by omarchy-qobuz'

readonly CLI_LINK=$HOME/.local/bin/omarchy-qobuz
readonly CLI_TARGET=$PLUGIN_DIR/bin/omarchy-qobuz

say() { printf '%s\n' "$*"; }
warn() { printf 'Warning: %s\n' "$*" >&2; }
fail() {
  printf 'Error: %s\n' "$*" >&2
  exit 1
}

# Runs a command, or only says so during a dry run.
run() {
  if [[ ${dry_run:-false} == "true" ]]; then
    say "  would run: $*"
  else
    "$@"
  fi
}

ask() {
  [[ ${unattended:-false} == "false" && -t 0 ]] || return 1
  local answer
  read -rp "$1 [y/N] " answer
  [[ $answer == [yY]* ]]
}

refuse_root() {
  (( EUID != 0 )) || fail "run this as yourself, not as root or with sudo"
}

plugin_on_bar() {
  jq -e --arg id "$PLUGIN_ID" '[.bar.layout[]?[]?.id] | index($id) != null' "$SHELL_CONFIG" >/dev/null 2>&1
}

plugin_answers() {
  omarchy-shell omarchy-qobuz status 2>/dev/null | jq -e .success >/dev/null 2>&1
}

wait_for_plugin() {
  for _ in {1..50}; do
    plugin_answers && return
    sleep 0.1
  done
  return 1
}

# Whether the plugin was updated after the shell started. The shell keeps the
# code it has loaded until it is restarted itself; reloading its plugins runs
# the old code again. A fresh clone has one reflog entry, and is loaded as new.
runs_old_code() {
  local updated pid age
  (( $(git -C "$PLUGIN_DIR" reflog 2>/dev/null | wc -l) > 1 )) || return 1
  updated=$(git -C "$PLUGIN_DIR" reflog -1 --date=unix --format=%gd | tr -dc '0-9')
  pid=$(qs list -p "$OMARCHY_PATH/shell" --json 2>/dev/null | jq -r '.[0].pid')
  age=$(ps -o etimes= -p "$pid" 2>/dev/null) || return 1
  (( updated > $(date +%s) - age ))
}

# Copies the files this project may touch into a new timestamped directory,
# and prints its path.
make_backup() {
  local backup file
  mkdir -p "$STATE_DIR/backups"
  backup=$(mktemp -d "$STATE_DIR/backups/$(date +%Y%m%d-%H%M%S).XXX")
  for file in "$SHELL_CONFIG" "$HYPR_CONFIG" "$HYPR_BINDING" "$CONFIG_DIR/config.json"; do
    [[ -e $file ]] && cp -L --preserve=mode,timestamps "$file" "$backup/${file##*/}"
  done
  printf '%s\n' "$backup"
}

# Writes through a symlink rather than replacing it, so a configuration kept in
# a dotfiles repository stays there.
write_file() {
  local target=$1
  cat >"$target"
}
