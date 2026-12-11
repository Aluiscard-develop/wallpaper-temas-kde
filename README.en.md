<p align="center"><img src="media/icono.svg" width="128" alt="Wallux icon"></p>

# Wallux

**Your Wallpaper Engine wallpapers on your Linux desktop.** Lightweight, written in Rust, for KDE Plasma 6.

[Leer en español](README.md)

> Status: **MVP done** (milestones R0–R13). Details and measurements are in
> [`doc/estado-implementacion.md`](doc/estado-implementacion.md) (in Spanish). It used to be called
> `wegestor`: installing Wallux moves your data over and removes the old version.

Wallpaper Engine (Steam + Proton) can't set wallpapers on a Linux desktop. Wallux can: it draws
them with its own Vulkan renderer and manages them, with no other plugin to install.

- **A window** to browse your installed wallpapers with thumbnails, search them by name, type and
  tag, and set them on one screen or on all of them.
- **A full-screen picker** on **Ctrl+Alt+Shift+W** (or the shortcut you choose under "Screens" or
  with `wallux atajo Meta+F9`): ← → to choose, ↑ ↓ to switch lists, Enter sets it on the screen
  you're on, Shift+Enter on all of them, Esc closes. M switches mode (carousel, grid, depth, fan, wheel, honeycomb and stack), A the opening animation (random unless you pick one) and Shift+A an extra animation when applying (none by default: only the desktop transition plays); the chosen card plays a few seconds of its video (or animated GIF) when you stay on it. `/`
  searches (title or tag; `-word` excludes), Tab filters by type, Alt+← → changes the sort order,
  R jumps to a random one, F marks a favorite, Shift+F shows only favorites, Space flips the card
  to show its details, and T applies the wallpaper's colors to all of Plasma (Shift+T for a light
  scheme).
- **Color themes** taken from the wallpaper: `wallux tema <id> [--claro]`; `wallux tema --quitar`
  or `wallux restaurar` bring back your previous scheme.
- **Wallpaper Engine playlists** played **with their order and interval**, plus **your own playlists** made in the window. How long each
  wallpaper lasts can be changed in either kind (`wallux intervalo Fondoslinux 10`); for Wallpaper
  Engine playlists it's stored in Wallux, without touching its `config.json`, and applies right
  away if the playlist is playing. Each screen can play its own at the same time, or one can span
  them all: `wallux propia ajustar Noches --pantalla 1` (or `todas` = all, `extendida` = spanned).
- **Screens like in Wallpaper Engine:** each monitor with its resolution and orientation, and how
  the wallpaper fits (fit, fill or stretch, with a preview), FPS, sound and volume; or one
  wallpaper spanned across all of them. `wallux pantallas`,
  `wallux ajustar --pantalla 1 --encaje recortar --fps 30`.
- **Uninstall wallpapers** from the window (card menu or button, with confirmation) or with
  `wallux desinstalar <id>`: Workshop items are hidden and their Steam page opens so you can
  unsubscribe; your own projects go to the trash; the ones bundled with Wallpaper Engine are
  hidden (`wallux mostrar <id>` brings them back).
- **Reversible**: "Restore desktop" (or `wallux restaurar`) brings back the wallpaper and the
  settings you had before using it, whatever they were.

Lightweight: the rotator uses ~4 MB and 0% CPU when idle; the window (~50 MB) and the picker
(~65 MB) close completely. No network, no telemetry, and it never writes to Wallpaper Engine's
files.

The window and the picker follow your system language: Spanish if it's Spanish, English
otherwise. The command-line tool and its messages are in Spanish for now.

## Requirements

- KDE Plasma 6 (tested on Wayland, CachyOS) and a GPU with Vulkan. If you used
  `wallpaper-engine-kde-plugin`, you can keep it (`wallux motor plugin`) or remove it.
- Wallpaper Engine from Steam (app 431960). Wallux finds it on its own in `~/.local/share/Steam`,
  `~/.steam`, Flatpak or Snap Steam, and in any library on another drive. If it still doesn't see
  it, set the folder in `~/.config/wallux/config.toml` (`steam = "~/path"`) or in `WALLUX_STEAM`.
- Stable Rust (to build it; the installer tells you if it's missing).

## Installation

```bash
git clone https://github.com/Aluiscard-develop/Wallux
cd Wallux
empaquetado/instalar.sh                          # binaries in ~/.local/bin, launchers and shortcut
systemctl --user enable --now wallux           # optional: so playlists advance on their own
```

To update: `git pull` and run `empaquetado/instalar.sh` again (it keeps your shortcut and restarts
the rotator if it was running).

### Uninstall

```bash
empaquetado/desinstalar.sh          # restores the desktop and removes Wallux; keeps your playlists
empaquetado/desinstalar.sh --todo   # also deletes your own playlists, hidden items and settings
```

It doesn't touch Wallpaper Engine.

## Command line

The commands are in Spanish: `fondos` (wallpapers), `poner` (set), `reproducir` (play),
`siguiente`/`anterior` (next/previous), `detener` (stop), `estado` (status), `atajo` (shortcut),
`propia` (own playlist), `desinstalar` (uninstall), `mostrar` (show), `agregar` (add),
`restaurar` (restore).

```bash
wallux fondos --buscar neon --tipo video --etiqueta Anime
wallux playlists -d
wallux poner 2799397646 --pantalla 1
wallux reproducir Fondoslinux [--we|--propia] [--pantalla N]
wallux siguiente | anterior | detener | estado
wallux intervalo Fondoslinux 10 [--orden secuencial]   # --original goes back to Wallpaper Engine's
wallux atajo Meta+F9                             # picker shortcut; --quitar, --original
wallux propia crear Noches && wallux propia anadir Noches 2799397646 1616446193
wallux desinstalar 2799397646                  # Workshop: hides it and opens Steam; own: --si
wallux mostrar 2799397646                      # if you didn't unsubscribe after all
wallux agregar ~/Pictures/beach.jpg --etiqueta Beach   # image, video or web folder to Wallux
wallux workshop                                # opens the Workshop in Steam to subscribe
wallux restaurar
```

## Troubleshooting

| Symptom | What to do |
|---|---|
| "no hay sesión de D-Bus" or "plasmashell no está en marcha" (no D-Bus session, plasmashell isn't running) | Wallux talks to Plasma: run it inside your KDE Plasma 6 session, not over SSH or from another session. |
| `wallux fondos` says "0 de 0 fondos" | It didn't find Wallpaper Engine: set the Steam folder with `WALLUX_STEAM` or `steam = "…"` in `~/.config/wallux/config.toml`. |
| The desktop wallpaper doesn't change | Check that the renderer is running: `systemctl --user status wallux-render`. With the Wallpaper Engine plugin, its "global mode" must be off. |
| A web wallpaper shows up blank | Wallux needs `qt6-webengine`. If you use the Wallpaper Engine plugin, it's a bug of its own with Qt 6.14: apply `sudo parches/plugin-web.sh` (`sudo parches/plugin-web.sh deshacer` reverts it) and restart Plasma. |
| The playlist doesn't advance on its own | The rotator isn't running: `systemctl --user enable --now wallux`; `wallux estado` confirms it. |
| The shortcut doesn't open the picker | Another action uses it: choose another one with `wallux atajo Meta+F9` or under "Screens". |
| I want everything back as it was | `wallux restaurar` (or "Restore desktop" in the window). |

Command-line errors exit with code 2 when it's something you can fix (a name or an option) and 3
when the system failed (D-Bus, permissions, disk).

## Development

```bash
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

The code, commits and design documents are in Spanish. The design notes live in [`doc/`](doc/),
starting with [`doc/00-vision-y-principios.md`](doc/00-vision-y-principios.md) (vision) and
[`doc/01-arquitectura.md`](doc/01-arquitectura.md) (architecture).

The window's English text is in
[`crates/wallux-ventana/lang/en/LC_MESSAGES/wallux-ventana.po`](crates/wallux-ventana/lang/en/LC_MESSAGES/wallux-ventana.po)
and in the table at the end of
[`crates/wallux-ventana/src/idioma.rs`](crates/wallux-ventana/src/idioma.rs). Corrections are
welcome.

## License

[MIT](LICENSE).

Wallpaper Engine is a trademark of its owners. This project isn't affiliated with them, doesn't
include or redistribute wallpapers, and only reads the files you already have installed.
