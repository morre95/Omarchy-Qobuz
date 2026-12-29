#!/bin/bash

# Downloads the ZBQ player from its own GitHub releases into your home
# directory, checks it against the published checksum, and adds it to the
# application launcher. ZBQ is a separate project, not part of this one.

set -euo pipefail

readonly REPOSITORY=matthewprince/zbq
readonly APP_ID=lol.zbq.ZBQ
readonly DATA_HOME=${XDG_DATA_HOME:-$HOME/.local/share}
readonly APP_DIR=$DATA_HOME/zbq
readonly LINK=$HOME/.local/bin/zbq

fail() {
  printf 'Error: %s\n' "$*" >&2
  exit 1
}

case ${1:-} in
  "" | --yes) ;;
  *) echo "Usage: scripts/get-zbq.sh [--yes]" >&2; exit 2 ;;
esac

(( EUID != 0 )) || fail "run this as yourself, not as root"
[[ $(uname -m) == "x86_64" ]] || fail "ZBQ is only published for x86_64"
[[ ! -e $LINK || $(readlink "$LINK") == "$APP_DIR/ZBQ.AppImage" ]] || fail "$LINK exists and was not made by this script"

release=$(curl -fsSL "https://api.github.com/repos/$REPOSITORY/releases/latest") || fail "cannot reach GitHub"
image=$(jq -r '[.assets[] | select(.name | test("^ZBQ-[0-9.]+-x86_64\\.AppImage$"))][0] | "\(.name) \(.size)"' <<<"$release")
read -r name size <<<"$image"
[[ $name == ZBQ-* ]] || fail "the latest release has no AppImage"
tag=$(jq -r .tag_name <<<"$release")
[[ $tag =~ ^v[0-9.]+$ ]] || fail "unexpected release name: $tag"

echo "This downloads $name ($((size / 1000000)) MB) from github.com/$REPOSITORY into $APP_DIR."
if [[ ${1:-} != "--yes" ]]; then
  read -rp "Continue? [y/N] " answer
  [[ $answer == [yY]* ]] || exit 1
fi

mkdir -p "$APP_DIR" "${LINK%/*}" "$DATA_HOME/applications" "$DATA_HOME/icons/hicolor/256x256/apps"
download=$(mktemp -d "$APP_DIR/.download.XXXXXX")
trap 'rm -rf "$download"' EXIT
cd "$download"
base=https://github.com/$REPOSITORY/releases/download/$tag
curl -fL --progress-bar -o "$name" "$base/$name"
curl -fsSL -o checksum "$base/$name.sha256"
echo "$(cut -d' ' -f1 checksum)  $name" | sha256sum --check --quiet || fail "the checksum does not match; nothing was installed"

chmod +x "$name"
icon=usr/share/icons/hicolor/256x256/apps/$APP_ID.png
"./$name" --appimage-extract "$icon" >/dev/null
if [[ -f squashfs-root/$icon ]]; then
  cp "squashfs-root/$icon" "$DATA_HOME/icons/hicolor/256x256/apps/$APP_ID.png"
else
  echo "Warning: the AppImage holds no icon where one was expected" >&2
fi
mv "$name" "$APP_DIR/ZBQ.AppImage"
ln -sfn "$APP_DIR/ZBQ.AppImage" "$LINK"
cat >"$DATA_HOME/applications/$APP_ID.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=ZBQ
Comment=Qobuz player
Exec=$LINK %U
Icon=$APP_ID
Categories=AudioVideo;Audio;Player;
StartupWMClass=$APP_ID
DESKTOP

echo "Installed ZBQ $tag. Start it with: zbq"
