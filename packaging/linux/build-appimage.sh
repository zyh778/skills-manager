#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -lt 4 ]; then
  echo "Usage: $0 <binary_path> <tag> <output_dir> <appimagetool_path>" >&2
  exit 1
fi

BIN_PATH="$(readlink -f "$1")"
TAG="$2"
OUT_DIR="$(mkdir -p "$3" && readlink -f "$3")"
APPIMAGETOOL="$(readlink -f "$4")"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

APPDIR="${WORK_DIR}/SkillsManager.AppDir"
mkdir -p \
  "${APPDIR}/usr/bin" \
  "${APPDIR}/usr/share/applications" \
  "${APPDIR}/usr/share/icons/hicolor/scalable/apps" \
  "${APPDIR}/usr/share/icons/hicolor/512x512/apps"

install -m 0755 "$BIN_PATH" "${APPDIR}/usr/bin/skills-manager"
install -m 0644 "${REPO_ROOT}/packaging/linux/skills-manager.desktop" \
  "${APPDIR}/usr/share/applications/skills-manager.desktop"
install -m 0644 "${REPO_ROOT}/packaging/linux/skills-manager.desktop" \
  "${APPDIR}/skills-manager.desktop"
install -m 0644 "${REPO_ROOT}/crates/gui/assets/brand/app_logo.svg" \
  "${APPDIR}/usr/share/icons/hicolor/scalable/apps/skills-manager.svg"
install -m 0644 "${REPO_ROOT}/crates/gui/assets/brand/app_logo.png" \
  "${APPDIR}/usr/share/icons/hicolor/512x512/apps/skills-manager.png"
install -m 0644 "${REPO_ROOT}/crates/gui/assets/brand/app_logo.png" \
  "${APPDIR}/skills-manager.png"
ln -sf skills-manager.png "${APPDIR}/.DirIcon"

cat > "${APPDIR}/AppRun" <<'EOF'
#!/bin/sh
set -e
HERE="$(dirname "$(readlink -f "$0")")"
export PATH="$HERE/usr/bin:$PATH"
exec "$HERE/usr/bin/skills-manager" "$@"
EOF
chmod 0755 "${APPDIR}/AppRun"

OUT_APPIMAGE="${OUT_DIR}/skills-manager-${TAG}-linux-amd64.AppImage"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGETOOL" --no-appstream "$APPDIR" "$OUT_APPIMAGE"
chmod 0755 "$OUT_APPIMAGE"

echo "Built AppImage: ${OUT_APPIMAGE}"
