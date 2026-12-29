# Installation

## What the installer does

`./install.sh` runs these steps. Each is skipped if it is already done, so you
can run it again at any time.

| Step | What changes |
| --- | --- |
| Backup | Copies `shell.json`, `hyprland.lua` and your settings to `~/.local/state/omarchy-qobuz/backups/<time>/` |
| Plugin | Clones the checkout to `~/.config/omarchy/plugins/morre95.qobuz` with `omarchy plugin add` |
| Bar | Adds the widget after the workspaces with `omarchy plugin enable` |
| Command | Links `~/.local/bin/omarchy-qobuz` to the plugin |
| Configuration | Creates `~/.config/omarchy-qobuz/config.json` if there is none |
| Key binding | Only if you say yes: adds `~/.config/hypr/omarchy-qobuz.lua` and one `require` line to `hyprland.lua` |

If a step fails, the ones before it are undone. Only committed changes in the
checkout are installed.

## Options

| Option | Effect |
| --- | --- |
| `--check` | Only check the requirements |
| `--dry-run` | Show the steps, change nothing |
| `--no-deps` | Don't offer to install missing packages |
| `--unattended` | Never ask. Missing packages are an error, and no key binding is added |
| `--keybinding`, `--no-keybinding` | Decide about `SUPER+CTRL+M` up front |

Don't run the scripts with `sudo`. If packages are missing, only that step asks
for your password. Everything needed is in the official repositories; nothing
comes from the AUR.

## Installing by hand

Omarchy can install the plugin on its own:

```bash
omarchy plugin add https://github.com/morre95/Omarchy-Qobuz.git --enable
```

That gives you the widget and the panel. For the command, the configuration file
or the key binding, run the installer from the plugin afterwards:

```bash
~/.config/omarchy/plugins/morre95.qobuz/install.sh
```

## The player

`scripts/get-zbq.sh` asks first, then downloads the latest
[ZBQ](https://github.com/matthewprince/zbq) AppImage from its GitHub releases and
compares it with the checksum published there. That catches a broken download; it
can't prove who made the file. The script adds:

- `~/.local/share/zbq/ZBQ.AppImage`
- `~/.local/bin/zbq`
- a launcher entry and an icon under `~/.local/share`

Remove those files to uninstall ZBQ. The uninstaller leaves them alone.

## Moving to another computer

Copy `~/.config/omarchy-qobuz/` to the other computer, before or after you install
there, to bring your settings and hooks along. The installer keeps a configuration
that already exists.

## Updating

```bash
./update.sh
```

It backs up, fast-forwards the installed plugin from its Git remote, adds anything
a newer version needs, and runs the doctor. It stops without changing anything if
you have edited the plugin. `omarchy plugin update morre95.qobuz` updates just the
plugin.

The shell keeps running the old version until it is restarted. The updater offers
to do that; after `omarchy plugin update`, run `omarchy restart shell` yourself.
The bar is gone for a moment, and your windows stay as they are.

Your configuration file is never rewritten. New settings use their defaults until
you add them.

## Uninstalling

```bash
./uninstall.sh
```

| Option | Effect |
| --- | --- |
| `--keep-config` | Keep settings, hooks and history without asking |
| `--purge` | Delete them, and the backups |
| `--restore-backup` | Put `shell.json` and `hyprland.lua` back as they were before the installation. This loses later changes to them, and is normally not needed |
| `--dry-run` | Show the steps, change nothing |
| `--unattended` | Never ask; keeps your settings unless `--purge` is given |
