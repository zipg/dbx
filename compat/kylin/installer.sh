#!/usr/bin/env bash
# DBX 麒麟/UOS 兼容包自解压安装器（末尾拼接 tar.gz 负载，不要单独执行本文件）。
#
#   ./DBX-<version>-linux-<arch>-installer            安装到用户目录（无需 root）
#   ./DBX-<version>-linux-<arch>-installer --uninstall 卸载（保留数据目录）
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

case "${1:-}" in
  --uninstall | -u) uninstall ;;
  --version) echo "$APP_VERSION"; exit 0 ;;
  --help | -h)
    printf 'DBX %s 麒麟兼容版安装器\n\n  %s            安装\n  %s --uninstall  卸载\n' \
      "$APP_VERSION" "$0" "$0"
    exit 0
    ;;
esac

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
info "卸载：$APP_DIR/uninstall"
case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *) warn "$BIN_DIR 不在 PATH 中，命令行启动请用绝对路径" ;;
esac

exit 0
__PAYLOAD_BELOW__
