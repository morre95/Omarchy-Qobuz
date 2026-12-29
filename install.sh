#!/bin/bash

# Installs Omarchy-Qobuz for the current user: the shell plugin, its place on
# the bar, the omarchy-qobuz command and a configuration file. Running it again
# only adds what is missing. A failure undoes the steps taken so far.

set -euo pipefail

root=$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)
# shellcheck source=scripts/common.sh
source "$root/scripts/common.sh"

usage() {
  cat <<'USAGE'
Usage: ./install.sh [options]

  --check          Only check the requirements
  --dry-run        Show what would be done, and change nothing
  --no-deps        Don't offer to install missing packages
  --unattended     Never ask; missing packages are an error
  --keybinding     Bind SUPER+CTRL+M to the panel without asking
  --no-keybinding  Don't add or offer a key binding
  --help           Show this text
USAGE
}

check_only=false dry_run=false install_deps=true unattended=false keybinding=ask
while (( $# )); do
  case $1 in
    --check) check_only=true ;;
    --dry-run) dry_run=true ;;
    --no-deps) install_deps=false ;;
    --unattended) unattended=true ;;
    --keybinding) keybinding=yes ;;
    --no-keybinding) keybinding=no ;;
    --help | -h) usage; exit ;;
    *) printf 'Unknown option: %s\n\n' "$1" >&2; usage >&2; exit 2 ;;
  esac
  shift
done

# Command and package pairs. All of them come with a standard Omarchy.
readonly REQUIRED=(git:git jq:jq pactl:libpulse python3:python notify-send:libnotify)

missing_packages() {
  local pair
  for pair in "${REQUIRED[@]}"; do
    command -v "${pair%%:*}" >/dev/null || printf '%s\n' "${pair#*:}"
  done
}

check_requirements() {
  refuse_root
  command -v omarchy-plugin-add omarchy-shell >/dev/null ||
    fail "this needs Omarchy 4 or later, with its Quickshell-based shell"
  omarchy-shell shell ping >/dev/null 2>&1 ||
    fail "the Omarchy shell is not running. Run this inside your desktop session"
  [[ -f $SHELL_CONFIG ]] || fail "$SHELL_CONFIG does not exist"
  jq empty "$SHELL_CONFIG" 2>/dev/null || fail "$SHELL_CONFIG is not valid JSON; fix it first"

  mapfile -t missing < <(missing_packages)
  (( ${#missing[@]} == 0 )) || install_packages "${missing[@]}"
  say "Requirements: OK"
  command -v zbq >/dev/null ||
    say "Player: ZBQ was not found. Get it with scripts/get-zbq.sh, or set another in the configuration."
}

install_packages() {
  say "Missing packages: $*"
  [[ $install_deps == "true" && $check_only == "false" ]] || fail "install them with: omarchy pkg add $*"
  if [[ $dry_run == "true" ]] || ask "Install them with pacman?"; then
    run omarchy pkg add "$@"
  else
    fail "cannot continue without: $*"
  fi
}

# ----------------------------------------------------------------- rollback

undo_steps=()
rollback() {
  local status=$? i
  trap - EXIT
  (( status != 0 && ${#undo_steps[@]} > 0 )) || exit "$status"
  warn "installation failed; undoing the steps taken"
  for ((i = ${#undo_steps[@]} - 1; i >= 0; i--)); do
    "${undo_steps[i]}" || warn "could not undo: ${undo_steps[i]}"
  done
  exit "$status"
}

undo_plugin() { omarchy plugin remove "$PLUGIN_ID" --yes; }
undo_placement() { omarchy plugin disable "$PLUGIN_ID"; }
undo_command() { rm -f "$CLI_LINK"; }
undo_config() { rm -f "$CONFIG_DIR/config.json"; }
undo_keybinding() {
  rm -f "$HYPR_BINDING"
  write_file "$HYPR_CONFIG" <"$backup/hyprland.lua"
}

# -------------------------------------------------------------------- steps

add_plugin() {
  if [[ -d $PLUGIN_DIR ]]; then
    say "Plugin: already installed (update it with ./update.sh)"
    return
  fi
  [[ -z $(git -C "$root" status --porcelain 2>/dev/null) ]] ||
    warn "this checkout has uncommitted changes; only what is committed gets installed"
  say "Plugin: installing into $PLUGIN_DIR"
  run omarchy plugin add "$root" --yes
  undo_steps+=(undo_plugin)
  # Updates should come from where this checkout came from, not from here.
  local origin
  if origin=$(git -C "$root" remote get-url origin 2>/dev/null); then
    run git -C "$PLUGIN_DIR" remote set-url origin "$origin"
  fi
}

place_on_bar() {
  if plugin_on_bar; then
    say "Bar: the widget is already there"
    return
  fi
  local placement=(--section left)
  jq -e '[.bar.layout[]?[]?.id] | index("omarchy.workspaces") != null' "$SHELL_CONFIG" >/dev/null &&
    placement=(--after omarchy.workspaces)
  say "Bar: adding the widget (${placement[*]})"
  run omarchy plugin enable "$PLUGIN_ID" "${placement[@]}"
  undo_steps+=(undo_placement)
}

link_command() {
  if [[ $(readlink "$CLI_LINK" 2>/dev/null) == "$CLI_TARGET" ]]; then
    say "Command: already linked"
    return
  fi
  if [[ -e $CLI_LINK || -L $CLI_LINK ]]; then
    fail "$CLI_LINK exists and is not from this project; move it away first"
  fi
  say "Command: linking $CLI_LINK"
  run mkdir -p "${CLI_LINK%/*}"
  run ln -s "$CLI_TARGET" "$CLI_LINK"
  undo_steps+=(undo_command)
}

create_config() {
  if [[ -e $CONFIG_DIR/config.json ]]; then
    say "Configuration: keeping $CONFIG_DIR/config.json"
    return
  fi
  say "Configuration: creating $CONFIG_DIR/config.json"
  run mkdir -p "$CONFIG_DIR"
  run cp "$root/config/config.json" "$CONFIG_DIR/config.json"
  undo_steps+=(undo_config)
}

wants_keybinding() {
  [[ $keybinding == "yes" ]] && return
  [[ $keybinding == "ask" && $dry_run == "false" ]] && ask "Bind SUPER+CTRL+M to the music panel?"
}

add_keybinding() {
  if [[ -f $HYPR_CONFIG ]] && grep -qF "$HYPR_REQUIRE" "$HYPR_CONFIG"; then
    say "Key binding: already there"
    return
  fi
  wants_keybinding || return 0
  [[ -f $HYPR_CONFIG ]] || fail "$HYPR_CONFIG does not exist, so there is nowhere to add the key binding"
  if hyprctl binds -j 2>/dev/null | jq -e 'any(.[]; .modmask == 68 and (.key | ascii_downcase) == "m")' >/dev/null 2>&1; then
    warn "SUPER+CTRL+M is already bound; not adding a key binding"
    return
  fi
  say "Key binding: SUPER+CTRL+M, in $HYPR_BINDING"
  if [[ $dry_run == "true" ]]; then
    say "  would add to $HYPR_CONFIG: $HYPR_REQUIRE"
    return
  fi
  undo_steps+=(undo_keybinding)
  cp "$root/config/keybinding.lua" "$HYPR_BINDING"
  printf '\n%s\n' "$HYPR_REQUIRE" >>"$HYPR_CONFIG"
  verify_hyprland
}

verify_hyprland() {
  hyprctl reload >/dev/null 2>&1 || return 0
  local errors
  errors=$(hyprctl configerrors 2>/dev/null)
  [[ $errors != *omarchy-qobuz* ]] || fail "Hyprland rejected the key binding: $errors"
}

write_record() {
  jq -n --arg version "$(jq -r .version "$root/manifest.json")" --arg backup "$backup" \
    --arg installed "$(date --iso-8601=seconds)" \
    '{version: $version, installed: $installed, backup: $backup}' >"$INSTALL_RECORD"
}

main() {
  check_requirements
  [[ $check_only == "false" ]] || exit 0

  if [[ $dry_run == "true" ]]; then
    say "Dry run: nothing will be changed."
  else
    backup=$(make_backup)
    say "Backup: $backup"
    trap rollback EXIT
  fi

  add_plugin
  place_on_bar
  link_command
  create_config
  add_keybinding
  [[ $dry_run == "false" ]] || exit 0

  wait_for_plugin || fail "the plugin does not answer. Look for errors with: qs log -p \"\$OMARCHY_PATH/shell\""
  # The first record names the backup from before this project was installed.
  [[ -f $INSTALL_RECORD ]] || write_record
  trap - EXIT

  say ""
  say "Installed. Click the note in the bar, or run: omarchy-qobuz help"
  [[ :$PATH: == *":$HOME/.local/bin:"* ]] || warn "$HOME/.local/bin is not on your PATH, so the command needs its full path"
}

main
