#!/usr/bin/env bash
# Dalil user-local installer (no package manager required).
#
# Modes:
#   install.sh              install binary, desktop entry, icons and the
#                           FileManager1 D-Bus service file. Asks before
#                           becoming the default file manager.
#   install.sh --picker     also route the xdg-desktop-portal FileChooser
#                           to Dalil (listed apps get the Dalil picker,
#                           everything else is forwarded to GTK).
#   install.sh --no-picker  undo --picker.
#   install.sh --uninstall  undo everything and restore the previous
#                           default file manager.
#
# Idempotent: rerunning a mode overwrites the same files. Nothing here
# changes a system default without an explicit confirmation or flag.
set -euo pipefail

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
BINARY="${DALIL_BINARY:-$ROOT_DIR/target/release/dalil}"

BIN_DIR="$PREFIX/bin"
APPS_DIR="$PREFIX/share/applications"
ICON_ROOT="$PREFIX/share/icons/hicolor"
CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
PREVIOUS_FILE="$CONFIG_HOME/dalil/previous-file-manager"
FM1_SERVICE="$DATA_HOME/dbus-1/services/org.freedesktop.FileManager1.service"
PORTAL_SERVICE="$DATA_HOME/dbus-1/services/org.freedesktop.impl.portal.desktop.dalil.service"
PORTALS_DIR="$DATA_HOME/xdg-desktop-portal/portals"
PORTAL_DROPIN="$CONFIG_HOME/systemd/user/xdg-desktop-portal.service.d/dalil.conf"
DESKTOP_RAW="${XDG_CURRENT_DESKTOP:-}"
DESKTOP_FIRST="${DESKTOP_RAW%%:*}"
DESKTOP_LOWER="$(printf '%s' "${DESKTOP_FIRST:-dalil}" | tr '[:upper:]' '[:lower:]')"
PORTALS_CONF="$CONFIG_HOME/xdg-desktop-portal/${DESKTOP_LOWER}-portals.conf"

die() { printf 'error: %s\n' "$*" >&2; exit 1; }

usage() {
  cat <<'EOF'
Usage: install.sh [--picker | --no-picker | --uninstall | --help]

  (no flag)     Install Dalil for this user (binary, desktop entry, icons,
                FileManager1 D-Bus service). Asks before becoming the
                default file manager.
  --picker      Route the portal FileChooser to Dalil's picker for listed
                apps (brave, chrome, chromium, code, antigravity, ...);
                other apps keep the GTK picker. Undo with --no-picker.
  --no-picker   Undo --picker.
  --uninstall   Remove Dalil's user-local files and restore the previous
                default file manager.
EOF
}

# Remember the current default file manager before Dalil replaces it.
# First remembered value wins; Dalil itself is never remembered.
remember_previous() {
  command -v xdg-mime >/dev/null 2>&1 || return 0
  [[ -f "$PREVIOUS_FILE" ]] && return 0
  local current
  current="$(xdg-mime query default inode/directory 2>/dev/null || true)"
  if [[ -n "$current" && "$current" != "dalil.desktop" ]]; then
    install -d "$(dirname -- "$PREVIOUS_FILE")"
    printf '%s\n' "$current" > "$PREVIOUS_FILE"
    printf 'Remembered previous default file manager: %s\n' "$current"
  fi
}

restore_previous() {
  command -v xdg-mime >/dev/null 2>&1 || return 0
  [[ -f "$PREVIOUS_FILE" ]] || return 0
  local previous current
  previous="$(head -n1 -- "$PREVIOUS_FILE" | tr -d '[:space:]')"
  current="$(xdg-mime query default inode/directory 2>/dev/null || true)"
  if [[ -n "$previous" && "$previous" != "dalil.desktop" && "$current" == "dalil.desktop" ]]; then
    xdg-mime default "$previous" inode/directory || true
    printf 'Restored previous default file manager: %s\n' "$previous"
  fi
}

write_service_file() {
  # $1 = file, $2 = bus name
  install -d "$(dirname -- "$1")"
  cat > "$1" <<EOF
[D-BUS Service]
Name=$2
Exec=$BIN_DIR/dalil --service
EOF
  chmod 644 "$1"
}

restart_portal() {
  if command -v systemctl >/dev/null 2>&1; then
    systemctl --user daemon-reload >/dev/null 2>&1 || true
    systemctl --user restart xdg-desktop-portal.service >/dev/null 2>&1 || true
  fi
}

do_picker() {
  [[ -x "$BIN_DIR/dalil" ]] || die "Dalil is not installed at $BIN_DIR/dalil; run install.sh first"
  install -d "$PORTALS_DIR"
  # Mirror the system portal backends so XDG_DESKTOP_PORTAL_DIR (which
  # replaces the search path) still finds gtk/gnome/kde/etc.
  local system_dir=/usr/share/xdg-desktop-portal/portals
  if [[ -d "$system_dir" ]]; then
    local f
    for f in "$system_dir"/*.portal; do
      [[ -e "$f" ]] || continue
      ln -sfn -- "$f" "$PORTALS_DIR/$(basename -- "$f")"
    done
  fi
  local use_in="${DESKTOP_FIRST:-GNOME;KDE;Hyprland;XFCE}"
  cat > "$PORTALS_DIR/dalil.portal" <<EOF
[portal]
DBusName=org.freedesktop.impl.portal.desktop.dalil
Interfaces=org.freedesktop.impl.portal.FileChooser;
UseIn=$use_in
EOF
  chmod 644 "$PORTALS_DIR/dalil.portal"
  write_service_file "$PORTAL_SERVICE" org.freedesktop.impl.portal.desktop.dalil
  install -d "$(dirname -- "$PORTAL_DROPIN")"
  cat > "$PORTAL_DROPIN" <<EOF
[Service]
Environment=XDG_DESKTOP_PORTAL_DIR=$PORTALS_DIR
EOF
  chmod 644 "$PORTAL_DROPIN"

  install -d "$(dirname -- "$PORTALS_CONF")"
  if [[ -f "$PORTALS_CONF" ]]; then
    if ! grep -q '^FileChooser=dalil' "$PORTALS_CONF"; then
      [[ -f "$PORTALS_CONF.bak-dalil" ]] || cp -- "$PORTALS_CONF" "$PORTALS_CONF.bak-dalil"
      # Drop any existing FileChooser line, then put ours under [preferred].
      grep -v '^FileChooser=' "$PORTALS_CONF" > "$PORTALS_CONF.tmp" || true
      mv -f -- "$PORTALS_CONF.tmp" "$PORTALS_CONF"
      if grep -q '^\[preferred\]' "$PORTALS_CONF"; then
        awk 'BEGIN{done=0} {print} /^\[preferred\]/ && !done {print "FileChooser=dalil"; done=1}' \
          "$PORTALS_CONF" > "$PORTALS_CONF.tmp"
        mv -f -- "$PORTALS_CONF.tmp" "$PORTALS_CONF"
      else
        printf '\n[preferred]\nFileChooser=dalil\n' >> "$PORTALS_CONF"
      fi
    fi
  else
    cat > "$PORTALS_CONF" <<'EOF'
# Created by Dalil install.sh --picker; removed by --no-picker.
[preferred]
FileChooser=dalil
EOF
  fi
  chmod 644 "$PORTALS_CONF"
  restart_portal
  printf 'Dalil picker enabled for listed apps (see [picker] apps in config.toml).\n'
  printf 'Other apps keep the GTK picker. Undo with: install.sh --no-picker\n'
}

do_no_picker() {
  rm -f -- "$PORTAL_DROPIN" "$PORTAL_SERVICE" "$PORTALS_DIR/dalil.portal"
  if [[ -d "$PORTALS_DIR" ]]; then
    local f
    for f in "$PORTALS_DIR"/*.portal; do
      [[ -L "$f" ]] && rm -f -- "$f"
    done
    rmdir --ignore-fail-on-non-empty "$PORTALS_DIR" 2>/dev/null || true
  fi
  if [[ -f "$PORTALS_CONF.bak-dalil" ]]; then
    mv -f -- "$PORTALS_CONF.bak-dalil" "$PORTALS_CONF"
    printf 'Restored %s from backup.\n' "$PORTALS_CONF"
  elif [[ -f "$PORTALS_CONF" ]] && grep -q 'Created by Dalil install.sh' "$PORTALS_CONF"; then
    rm -f -- "$PORTALS_CONF"
  elif [[ -f "$PORTALS_CONF" ]]; then
    grep -v '^FileChooser=dalil' "$PORTALS_CONF" > "$PORTALS_CONF.tmp" || true
    mv -f -- "$PORTALS_CONF.tmp" "$PORTALS_CONF"
  fi
  restart_portal
  printf 'Dalil picker disabled; the system FileChooser backend is back.\n'
}

do_uninstall() {
  if [[ -e "$PORTALS_DIR/dalil.portal" || -e "$PORTAL_DROPIN" ]]; then
    do_no_picker
  fi
  restore_previous
  rm -f -- "$FM1_SERVICE" "$APPS_DIR/dalil.desktop" "$BIN_DIR/dalil"
  rm -f -- "$ICON_ROOT/scalable/apps/dalil.svg"
  local size
  for size in 16 24 32 48 64 128 256 512; do
    rm -f -- "$ICON_ROOT/${size}x${size}/apps/dalil.png"
  done
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APPS_DIR" || true
  fi
  printf 'Dalil user-local files removed. Config in %s/dalil was kept.\n' "$CONFIG_HOME"
}

case "${1:-}" in
  --help|-h) usage; exit 0 ;;
  --picker) do_picker; exit 0 ;;
  --no-picker) do_no_picker; exit 0 ;;
  --uninstall) do_uninstall; exit 0 ;;
  "") ;;
  *) usage >&2; die "unknown option: $1" ;;
esac

[[ -x "$BINARY" ]] || die "dalil binary not found at $BINARY; build it first with: cargo build --release"

install -Dm755 "$BINARY" "$BIN_DIR/dalil"
# Plasma may have a different PATH from the user's shell. Quote the absolute
# executable for the desktop entry, including the second layer of key escaping.
executable=$(realpath -- "$BIN_DIR/dalil")
[[ "$executable" != *$'\n'* && "$executable" != *$'\r'* ]] || die 'Unsupported newline in install path'
executable=${executable//\\/\\\\}
executable=${executable//\"/\\\"}
executable=${executable//\$/\\\$}
executable=${executable//\`/\\\`}
executable=${executable//\\/\\\\}
executable=${executable//%/%%}
install -d "$APPS_DIR"
entry=$(mktemp "$APPS_DIR/.dalil.XXXXXXXX")
trap 'rm -f -- "$entry"' EXIT
section=""
while IFS= read -r line || [[ -n "$line" ]]; do
  case "$line" in
    '['*']') section="$line"; printf '%s\n' "$line" ;;
    Exec=*)
      if [[ "$section" == "[Desktop Entry]" ]]; then
        printf 'Exec="%s" %%f\n' "$executable"
      else
        # Desktop Action (New Window): no file argument.
        printf 'Exec="%s"\n' "$executable"
      fi
      ;;
    *) printf '%s\n' "$line" ;;
  esac
done < "$ROOT_DIR/assets/linux/dalil.desktop" > "$entry"
chmod 644 "$entry"
mv -fT -- "$entry" "$APPS_DIR/dalil.desktop"
trap - EXIT
install -Dm644 "$ROOT_DIR/assets/icons/dalil.svg" "$ICON_ROOT/scalable/apps/dalil.svg"
for size in 16 24 32 48 64 128 256 512; do
  install -Dm644 "$ROOT_DIR/assets/icons/png/dalil-$size.png" \
    "$ICON_ROOT/${size}x${size}/apps/dalil.png"
done

# FileManager1 D-Bus activation: "Show in file manager" from other apps
# starts `dalil --service`, which opens the folder window on demand.
write_service_file "$FM1_SERVICE" org.freedesktop.FileManager1

# Refresh desktop/icon caches when the tools exist; missing tools are fine.
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APPS_DIR" || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t "$ICON_ROOT" || true
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
  kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
fi

case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *) printf 'warning: %s is not on PATH; add it or run %s/dalil directly.\n' "$BIN_DIR" "$BIN_DIR" >&2 ;;
esac

printf 'Installed Dalil into %s\n' "$PREFIX"

# Optional: default file manager. Only on explicit user action.
if [[ -t 0 ]] && command -v xdg-mime >/dev/null 2>&1; then
  printf '\nSet Dalil as the default file manager for this user?\n'
  printf 'This writes inode/directory associations to ~/.config/mimeapps.list (backed up first).\n'
  read -r -p 'Continue? [y/N] ' answer || answer=n
  case "$answer" in
    [yY] | [yY][eE][sS])
      remember_previous
      mimeapps="$CONFIG_HOME/mimeapps.list"
      if [[ -f "$mimeapps" ]]; then
        cp -- "$mimeapps" "$mimeapps.bak.$(date +%Y%m%d-%H%M%S)"
        printf 'Backed up %s\n' "$mimeapps"
      fi
      # Arch ships qtpaths outside PATH; xdg-mime's KDE backend needs it.
      if [[ ${KDE_SESSION_VERSION:-} == 6 && -x /usr/lib/qt6/bin/qtpaths ]]; then
        export PATH="$PATH:/usr/lib/qt6/bin"
      fi
      xdg-mime default dalil.desktop inode/directory
      if [[ "$(xdg-mime query default inode/directory)" == dalil.desktop ]]; then
        printf 'Dalil is now the default handler for inode/directory.\n'
      else
        printf 'Could not verify the folder association. Check your desktop settings.\n' >&2
      fi
      printf 'Note: KDE Plasma may still use its own component chooser; see System Settings > Applications > Default Applications.\n'
      ;;
    *)
      printf 'Keeping the current default file manager.\n'
      ;;
  esac
else
  printf '\nTo make Dalil the default file manager later, run:\n'
  printf '  xdg-mime default dalil.desktop inode/directory\n'
  printf 'Or use Settings > General inside Dalil (with confirmation + restore).\n'
fi
printf '\nOptional: route the file picker of listed apps to Dalil:\n'
printf '  %s --picker\n' "$0"
