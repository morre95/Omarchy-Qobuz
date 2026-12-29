#!/bin/bash

# Removes what install.sh added, and nothing else. Packages and the player stay.

set -euo pipefail

root=$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)
# shellcheck source=scripts/common.sh
source "$root/scripts/common.sh"

usage() {
  cat <<'USAGE'
Usage: ./uninstall.sh [options]

  --keep-config     Keep the configuration, hooks and listening history
  --purge           Delete them, and the backups, without asking
  --restore-backup  Put back shell.json and hyprland.lua as they were before the
                    installation, losing later changes to them
  --dry-run         Show what would be done, and change nothing
  --unattended      Never ask; keeps the configuration unless --purge is given
  --help            Show this text
USAGE
}

data=ask restore=false dry_run=false unattended=false
while (( $# )); do
  case $1 in
    --keep-config) data=keep ;;
    --purge) data=delete ;;
    --restore-backup) restore=true ;;
    --dry-run) dry_run=true ;;
    --unattended) unattended=true ;;
    --help | -h) usage; exit ;;
    *) printf 'Unknown option: %s\n\n' "$1" >&2; usage >&2; exit 2 ;;
  esac
  shift
done

remove_keybinding() {
  if [[ -f $HYPR_CONFIG ]] && grep -qF "$HYPR_REQUIRE" "$HYPR_CONFIG"; then
    say "Removing the key binding"
    if [[ $dry_run == "false" ]]; then
      local kept
      # grep finds no other lines in a file that holds only this one.
      kept=$(grep -vF "$HYPR_REQUIRE" "$HYPR_CONFIG" || true)
      write_file "$HYPR_CONFIG" <<<"$kept"
    fi
  fi
  [[ ! -f $HYPR_BINDING ]] || run rm "$HYPR_BINDING"
}

remove_command() {
  [[ $(readlink "$CLI_LINK" 2>/dev/null) == "$CLI_TARGET" ]] || return 0
  say "Removing the omarchy-qobuz command"
  run rm "$CLI_LINK"
}

remove_plugin() {
  [[ -d $PLUGIN_DIR ]] || return 0
  if [[ $dry_run == "false" && -n $(git -C "$PLUGIN_DIR" status --porcelain 2>/dev/null) ]]; then
    warn "$PLUGIN_DIR has changes of your own"
    ask "Delete them along with the plugin?" ||
      fail "nothing more was removed. Commit or move your changes, then run this again"
  fi
  say "Removing the plugin from the bar and from $PLUGIN_DIR"
  run omarchy plugin remove "$PLUGIN_ID" --yes
}

restore_backup() {
  local backup file
  backup=$(jq -r '.backup // empty' "$INSTALL_RECORD" 2>/dev/null) || true
  [[ -n $backup && -d $backup ]] || fail "there is no backup from the installation"
  for file in "$SHELL_CONFIG" "$HYPR_CONFIG"; do
    [[ -f $backup/${file##*/} ]] || continue
    say "Restoring $file"
    [[ $dry_run == "true" ]] || write_file "$file" <"$backup/${file##*/}"
  done
}

delete_data() {
  if [[ $data == "ask" ]] && ask "Delete the configuration, hooks, listening history and backups too?"; then
    data=delete
  fi
  if [[ $data != "delete" ]]; then
    say "Kept: $CONFIG_DIR and $STATE_DIR"
    return
  fi
  say "Deleting $CONFIG_DIR and $STATE_DIR"
  run rm -rf -- "$CONFIG_DIR" "$STATE_DIR"
}

main() {
  refuse_root
  # Leave the plugin's directory, which may be the one this was started from.
  cd "$HOME"
  if [[ $dry_run == "true" ]]; then
    say "Dry run: nothing will be changed."
  else
    say "Backup: $(make_backup)"
  fi
  remove_plugin
  remove_command
  remove_keybinding
  [[ $restore == "false" ]] || restore_backup
  if [[ $dry_run == "false" ]]; then
    hyprctl reload >/dev/null 2>&1 || true
    rm -f "$INSTALL_RECORD"
  fi
  delete_data
  say "Done."
}

main
exit
