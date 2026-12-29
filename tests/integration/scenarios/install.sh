#!/bin/bash
# Installing, repeating it, updating, failing half-way, and uninstalling.
# shellcheck disable=SC2329 # the helpers call these functions by name
# shellcheck source=tests/integration/lib.sh
source "$QOBUZ_TESTS/lib.sh"
make_source
config=$HOME/.config
shell_config=$config/omarchy/shell.json
original=$(jq -S . "$shell_config")
mkdir -p "$config/hypr"
printf 'require("hypr.bindings")\n' >"$config/hypr/hyprland.lua"

# Everything but what the shell and WirePlumber write on their own.
snapshot() { (cd "$HOME" && find .config .local -type f -not -path '.local/state/omarchy/*' -not -path '*/wireplumber/*' -print0 | sort -z | xargs -0 sha256sum; find .config .local -type l | sort) | sha256sum; }
widgets() { jq -c '[.bar.layout.left[].id]' "$shell_config"; }
layout() { jq -S . "$shell_config"; }

before=$(snapshot)
exits "refuses an unknown option" 2 "$source_copy/install.sh" --force
check "--check succeeds" "$source_copy/install.sh" --check
check "--dry-run succeeds" "$source_copy/install.sh" --dry-run --unattended --keybinding
is "neither changes a file" "$before" snapshot

# A file in the way makes the third step fail, after the plugin was added.
echo mine >"$HOME/.local/bin/omarchy-qobuz"
exits "stops at a command that is not ours" 1 "$source_copy/install.sh" --unattended
is "rolls the bar back" "$original" layout
check "rolls the plugin back" test ! -e "$config/omarchy/plugins/morre95.qobuz"
is "leaves the file in the way alone" "mine" cat "$HOME/.local/bin/omarchy-qobuz"
rm "$HOME/.local/bin/omarchy-qobuz"

check "installs" "$source_copy/install.sh" --unattended --keybinding
is "puts the widget after the workspaces" '["omarchy.menu","omarchy.workspaces","morre95.qobuz"]' widgets
check "links the command" omarchy-qobuz version
check "adds the key binding" grep -q omarchy-qobuz "$config/hypr/hyprland.lua"
check "keeps the user's own Hyprland lines" grep -q hypr.bindings "$config/hypr/hyprland.lua"
check "backs up shell.json" jq -e . "$HOME"/.local/state/omarchy-qobuz/backups/*/shell.json

jq '.bar.maxLength = 33' "$source_copy/config/config.json" >"$config/omarchy-qobuz/config.json"
installed=$(layout)
check "installs again" "$source_copy/install.sh" --unattended --keybinding
is "a second run leaves the bar alone" "$installed" layout
is "a second run keeps the settings" "33" jq .bar.maxLength "$config/omarchy-qobuz/config.json"
is "a second run adds one key binding" "1" grep -c omarchy-qobuz "$config/hypr/hyprland.lua"
check "doctor finds no errors" omarchy-qobuz doctor

plugin=$config/omarchy/plugins/morre95.qobuz
git -C "$plugin" remote set-url origin "$source_copy" 2>/dev/null || git -C "$plugin" remote add origin "$source_copy"
check "doctor finds a new installation up to date" bash -c "! omarchy-qobuz doctor | grep -q 'before the last update'"
sed -i 's/      version: manifest/      marker: "new code", version: manifest/' "$source_copy/plugin/Service.qml"
sleep 1 # git and ps count in whole seconds
jq '.version = "9.9.9"' "$source_copy/manifest.json" >"$source_copy/m" && mv "$source_copy/m" "$source_copy/manifest.json"
git -C "$source_copy" commit -qam "New version"
echo "// mine" >>"$plugin/plugin/lib/Audio.js"
exits "update refuses to touch local changes" 1 "$plugin/update.sh"
check "update keeps local changes" grep -q "// mine" "$plugin/plugin/lib/Audio.js"
exits "uninstall refuses to delete local changes unasked" 1 "$plugin/uninstall.sh" --unattended
git -C "$plugin" checkout -q plugin/lib/Audio.js
check "updates" "$plugin/update.sh"
is "installs the new version" "omarchy-qobuz 9.9.9" omarchy-qobuz version
check "doctor says that the shell runs the old code" bash -c "omarchy-qobuz doctor | grep -q 'before the last update'"
restart_shell
is "a restarted shell runs the new code" "new code" status_field .marker
check "doctor is content again" bash -c "! omarchy-qobuz doctor | grep -q 'before the last update'"
is "update keeps the settings" "33" jq .bar.maxLength "$config/omarchy-qobuz/config.json"

before=$(snapshot)
check "uninstall --dry-run succeeds" "$plugin/uninstall.sh" --dry-run --unattended
is "uninstall --dry-run changes nothing" "$before" snapshot
check "uninstalls" "$plugin/uninstall.sh" --unattended
is "restores the bar" "$original" layout
check "removes the plugin" test ! -e "$plugin"
check "removes the command" test ! -L "$HOME/.local/bin/omarchy-qobuz"
is "restores hyprland.lua" 'require("hypr.bindings")' cat "$config/hypr/hyprland.lua"
check "keeps the configuration" test -f "$config/omarchy-qobuz/config.json"
check "installs once more" "$source_copy/install.sh" --unattended --no-keybinding
check "uninstall --purge succeeds" "$source_copy/uninstall.sh" --purge --unattended
check "--purge deletes the configuration" test ! -e "$config/omarchy-qobuz"
finish
