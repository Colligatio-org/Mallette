#!/bin/bash
# 打 AppImage：runtime 头 + squashfs 镜像，不依赖 appimagetool。
# 用法：bash packaging/build-appimage.sh [项目根目录]
set -e

export PATH="$HOME/.cargo/bin:$PATH"

# 默认取脚本所在目录的上一级，避免写死任何本机路径
PROJ="${1:-$(cd "$(dirname "$0")/.." && pwd)}"
BIN="$PROJ/target/release/mallette"
ICON="$PROJ/assets/icon.png"
APP="$PROJ/target/AppDir"
OUT="$PROJ/dist"
RUNTIME="$PROJ/target/runtime-x86_64"
NAME="Mallette-1.0.0-rc2-x86_64.AppImage"

[ -x "$BIN" ] || { echo "二进制不存在：$BIN（先 cargo build --release）"; exit 1; }
[ -f "$ICON" ] || { echo "图标不存在：$ICON"; exit 1; }

rm -rf "$APP"
mkdir -p "$APP/usr/bin" \
         "$APP/usr/share/icons/hicolor/256x256/apps" \
         "$APP/usr/share/doc/mallette"
cp "$BIN" "$APP/usr/bin/mallette"
cp "$PROJ/packaging/mallette.desktop" "$APP/mallette.desktop"
cp "$PROJ/packaging/AppRun" "$APP/AppRun"
chmod +x "$APP/AppRun" "$APP/usr/bin/mallette"
cp "$ICON" "$APP/mallette.png"
cp "$ICON" "$APP/usr/share/icons/hicolor/256x256/apps/mallette.png"

# 分发文档：GPL 全文、字体 Apache-2.0 许可、说明
[ -f "$PROJ/assets/FONT-LICENSE.txt" ] && cp "$PROJ/assets/FONT-LICENSE.txt" "$APP/usr/share/doc/mallette/FONT-LICENSE.txt"
[ -f "$PROJ/LICENSE" ] && cp "$PROJ/LICENSE" "$APP/usr/share/doc/mallette/LICENSE"
[ -f "$PROJ/README.md" ] && cp "$PROJ/README.md" "$APP/usr/share/doc/mallette/README.md"
# 文档不需要可执行位
chmod 644 "$APP/usr/share/doc/mallette/"* 2>/dev/null || true
chmod 644 "$APP/mallette.desktop" "$APP/mallette.png" 2>/dev/null || true

mkdir -p "$PROJ/target"
if [ ! -s "$RUNTIME" ]; then
  echo "下载 AppImage runtime..."
  curl -sSL --retry 5 --max-time 180 -o "$RUNTIME" \
    https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64
  chmod +x "$RUNTIME"
fi
[ -s "$RUNTIME" ] || { echo "runtime 下载失败"; exit 1; }

rm -f "$PROJ/target/mallette.squashfs"
mksquashfs "$APP" "$PROJ/target/mallette.squashfs" -root-owned -noappend -comp gzip -b 262144 -no-progress >/dev/null

mkdir -p "$OUT"
cat "$RUNTIME" "$PROJ/target/mallette.squashfs" > "$OUT/$NAME"
chmod +x "$OUT/$NAME"
ls -lh "$OUT/$NAME"
