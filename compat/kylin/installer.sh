#!/usr/bin/env bash
# DBX 麒麟/UOS 兼容包自解压安装器（末尾拼接 tar.gz 负载，不要单独执行本文件）。
#
#   ./DBX-<version>-linux-<arch>-installer            安装到用户目录（无需 root）
#   ./DBX-<version>-linux-<arch>-installer --uninstall 卸载（保留数据目录）
#
# 如果所在目录是 noexec（常见于 /media、U 盘），直接执行会报「权限不够」，
# 此时用 `bash ./DBX-...-installer` 或先复制到 $HOME 再运行，两种方式等价。
set -euo pipefail

APP_ID="com.dbx.desktop"
APP_NAME="DBX"
APP_VERSION="__APP_VERSION__"

DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
APP_DIR="$DATA_HOME/$APP_ID/app"
DESKTOP_DIR="$DATA_HOME/applications"
BIN_DIR="$HOME/.local/bin"
DESKTOP_FILE="$DESKTOP_DIR/dbx.desktop"
LAUNCHER_LINK="$BIN_DIR/dbx"

info() { printf '\033[32m[dbx]\033[0m %s\n' "$*"; }
warn() { printf '\033[33m[dbx]\033[0m %s\n' "$*" >&2; }

uninstall() {
  rm -rf "$APP_DIR"
  rm -f "$DESKTOP_FILE" "$LAUNCHER_LINK"
  info "已卸载 $APP_NAME（数据目录 $DATA_HOME/$APP_ID/data 保留）"
  exit 0
}

NO_DESKTOP_ICON=0
for arg in "$@"; do
  case "$arg" in
    --no-desktop-icon) NO_DESKTOP_ICON=1 ;;
  esac
done

case "${1:-}" in
  --uninstall | -u) uninstall ;;
  --version) echo "$APP_VERSION"; exit 0 ;;
  --help | -h)
    printf 'DBX %s 麒麟兼容版安装器\n\n  %s                      安装（含桌面图标）\n  %s --no-desktop-icon   安装但不建桌面图标\n  %s --uninstall         卸载（保留数据目录）\n' \
      "$APP_VERSION" "$0" "$0" "$0"
    exit 0
    ;;
esac

self_dir="$(cd "$(dirname "$0")" && pwd)"
if command -v findmnt >/dev/null 2>&1 && findmnt -no OPTIONS -T "$self_dir" 2>/dev/null | grep -q noexec; then
  warn "$self_dir 所在挂载点是 noexec，直接执行安装器会失败"
  warn "请改用：bash "$0"   或先把文件复制到 \$HOME 再运行"
fi
for tool in awk tar; do
  command -v "$tool" >/dev/null 2>&1 || { warn "缺少 $tool，无法解包安装"; exit 1; }
done

payload_line="$(awk '/^__PAYLOAD_BELOW__$/{print NR + 1; exit}' "$0")"
if [ -z "$payload_line" ]; then
  warn "安装器负载缺失（文件被截断？）"
  exit 1
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
tail -n +"$payload_line" "$0" | tar -xzf - -C "$tmp"
[ -d "$tmp/DBX" ] || { warn "负载内容异常，找不到 DBX/ 目录"; exit 1; }

# 覆盖安装，但保留同级 data/（数据目录是 app/ 的兄弟目录）。
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR"
cp -a "$tmp/DBX/." "$APP_DIR/"
chmod +x "$APP_DIR/bin/dbx-desktop" "$APP_DIR/libexec/dbx-web-bin"

mkdir -p "$DESKTOP_DIR" "$BIN_DIR"
ln -sf "$APP_DIR/bin/dbx-desktop" "$LAUNCHER_LINK"

cat > "$DESKTOP_FILE" <<EOF
[Desktop Entry]
Type=Application
Name=$APP_NAME
Comment=Open-source database management tool
Exec=$APP_DIR/bin/dbx-desktop
Icon=$APP_DIR/share/icons/dbx.png
Terminal=false
Categories=Development;Database;
StartupWMClass=$APP_ID
Keywords=dbx;database;sql;mysql;postgres;redis;mongodb;
MimeType=text/x-sql;application/sql;x-scheme-handler/dbx;
EOF
update-desktop-database "$DESKTOP_DIR" >/dev/null 2>&1 || true

# 桌面图标：麒麟/UOS 的桌面目录名可能是 Desktop 或「桌面」，优先问 xdg-user-dir。
if [ "$NO_DESKTOP_ICON" = 0 ]; then
  desktop_target=""
  if [ -n "${XDG_DESKTOP_DIR:-}" ] && [ -d "${XDG_DESKTOP_DIR}" ]; then
    desktop_target="$XDG_DESKTOP_DIR"
  elif command -v xdg-user-dir >/dev/null 2>&1; then
    candidate="$(xdg-user-dir DESKTOP 2>/dev/null || true)"
    [ -n "$candidate" ] && [ -d "$candidate" ] && desktop_target="$candidate"
  fi
  if [ -z "$desktop_target" ]; then
    for candidate in "$HOME/Desktop" "$HOME/桌面"; do
      [ -d "$candidate" ] && desktop_target="$candidate" && break
    done
  fi
  if [ -n "$desktop_target" ]; then
    cp "$DESKTOP_FILE" "$desktop_target/dbx.desktop"
    chmod +x "$desktop_target/dbx.desktop"
    # GNOME 系（含 deepin/UOS）需要标记受信任，否则双击提示「不受信任的启动器」。
    gio set "$desktop_target/dbx.desktop" metadata::trusted true 2>/dev/null || true
    info "已创建桌面图标：$desktop_target/dbx.desktop"
  else
    warn "没找到桌面目录，跳过桌面图标（可用安装器 --no-desktop-icon 关闭此提示）"
  fi
fi

cat > "$APP_DIR/uninstall" <<EOF
#!/usr/bin/env bash
set -euo pipefail
rm -rf "$APP_DIR"
rm -f "$DESKTOP_FILE" "$LAUNCHER_LINK"
echo "已卸载 $APP_NAME（数据目录 $DATA_HOME/$APP_ID/data 保留）"
EOF
chmod +x "$APP_DIR/uninstall"

info "已安装 $APP_NAME $APP_VERSION 到 $APP_DIR"
info "启动：$APP_DIR/bin/dbx-desktop（或桌面菜单 / $LAUNCHER_LINK）"
info "卸载：$APP_DIR/uninstall 或 bash \"$0\" --uninstall"
case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *) warn "$BIN_DIR 不在 PATH 中，命令行启动请用绝对路径" ;;
esac

exit 0
__PAYLOAD_BELOW__
