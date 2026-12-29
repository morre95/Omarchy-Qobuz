#!/bin/bash

# Updates the installed plugin from its Git remote, fast-forward only, and adds
# anything a newer version needs. Your configuration is never rewritten:
# settings that a new version introduces take their defaults.

set -euo pipefail

root=$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)
# shellcheck source=scripts/common.sh
source "$root/scripts/common.sh"

case ${1:-} in
  "") ;;
  --help | -h) say "Usage: ./update.sh"; exit ;;
  *) printf 'Usage: ./update.sh\n' >&2; exit 2 ;;
esac

installed_version() {
  jq -r .version "$PLUGIN_DIR/manifest.json"
}

main() {
  refuse_root
  [[ -d $PLUGIN_DIR/.git ]] || fail "the plugin is not installed. Run ./install.sh first"
  if [[ -n $(git -C "$PLUGIN_DIR" status --porcelain) ]]; then
    git -C "$PLUGIN_DIR" status --short
    fail "$PLUGIN_DIR has changes of your own. Commit or stash them first; nothing was updated"
  fi

  local before
  before=$(installed_version)
  say "Backup: $(make_backup)"
  # Fetches, fast-forwards, validates, and rolls back a version that is broken.
  omarchy plugin update "$PLUGIN_ID" --yes
  "$PLUGIN_DIR/install.sh" --unattended --no-keybinding
  say "Version: $before -> $(installed_version)"
  if runs_old_code && ask "Restart the Omarchy shell now, to load the new version? The bar will be gone for a moment."; then
    omarchy restart shell
    wait_for_plugin || fail "the plugin does not answer after the restart"
  fi
  "$PLUGIN_DIR/scripts/doctor.sh"
}

main
exit
