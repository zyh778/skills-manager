#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -lt 3 ]; then
  echo "Usage: $0 <binary_path> <tag> <output_dir>" >&2
  exit 1
fi

BIN_PATH="$(readlink -f "$1")"
TAG="$2"
OUT_DIR="$(mkdir -p "$3" && readlink -f "$3")"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

RAW_VER="${TAG#v}"
# Debian policy: prerelease hyphen becomes tilde so 0.1.0~rc.1 sorts before 0.1.0
DEB_VERSION="$(printf '%s' "$RAW_VER" | tr '-' '~')"

WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

PKG_ROOT="${WORK_DIR}/pkg"
mkdir -p \
  "${PKG_ROOT}/DEBIAN" \
  "${PKG_ROOT}/usr/bin" \
  "${PKG_ROOT}/usr/share/applications" \
  "${PKG_ROOT}/usr/share/icons/hicolor/scalable/apps" \
  "${PKG_ROOT}/usr/share/icons/hicolor/512x512/apps" \
  "${PKG_ROOT}/usr/share/doc/skills-manager"

install -m 0755 "$BIN_PATH" "${PKG_ROOT}/usr/bin/skills-manager"
install -m 0644 "${REPO_ROOT}/packaging/linux/skills-manager.desktop" \
  "${PKG_ROOT}/usr/share/applications/skills-manager.desktop"
install -m 0644 "${REPO_ROOT}/crates/gui/assets/brand/app_logo.svg" \
  "${PKG_ROOT}/usr/share/icons/hicolor/scalable/apps/skills-manager.svg"
install -m 0644 "${REPO_ROOT}/crates/gui/assets/brand/app_logo.png" \
  "${PKG_ROOT}/usr/share/icons/hicolor/512x512/apps/skills-manager.png"
install -m 0644 "${REPO_ROOT}/README.md" \
  "${PKG_ROOT}/usr/share/doc/skills-manager/README.md"

SHLIB_WORK="${WORK_DIR}/shlib"
mkdir -p "${SHLIB_WORK}/debian"
cat > "${SHLIB_WORK}/debian/control" <<'EOF'
Source: skills-manager
Maintainer: Skills Manager Contributors <https://github.com/zyh778/skills-manager>

Package: skills-manager
Architecture: amd64
Description: AI Agent Skills and MCP unified desktop manager
EOF

SHLIB_DEPS="$(cd "$SHLIB_WORK" && dpkg-shlibdeps -O "$BIN_PATH" 2>/dev/null | sed -n 's/^shlibs:Depends=//p' || true)"
DEPENDS="${SHLIB_DEPS:-libc6}"
for dep in libxkbcommon0 libxkbcommon-x11-0 libfontconfig1; do
  if [[ ", ${DEPENDS}," != *", ${dep}"* ]]; then
    DEPENDS="${DEPENDS}, ${dep}"
  fi
done

INSTALLED_SIZE="$(du -sk "$PKG_ROOT" | cut -f1)"

cat > "${PKG_ROOT}/DEBIAN/control" <<EOF
Package: skills-manager
Version: ${DEB_VERSION}
Section: utils
Priority: optional
Architecture: amd64
Installed-Size: ${INSTALLED_SIZE}
Depends: ${DEPENDS}
Recommends: libwayland-client0, libvulkan1, xdg-desktop-portal
Maintainer: Skills Manager Contributors <https://github.com/zyh778/skills-manager>
Homepage: https://github.com/zyh778/skills-manager
Description: Unified desktop manager for AI Agent Skills and MCP servers
 Pure Rust native GUI application built with iced for discovering,
 toggling, syncing, installing, and managing AI Agent Skills and MCP
 configurations across Claude Code, Codex, Antigravity, Cursor, VS Code,
 and custom agents.
EOF

chmod 0755 "${PKG_ROOT}/DEBIAN"
chmod 0644 "${PKG_ROOT}/DEBIAN/control"

OUT_DEB="${OUT_DIR}/skills-manager_${DEB_VERSION}_amd64.deb"
dpkg-deb --root-owner-group --build "$PKG_ROOT" "$OUT_DEB"

dpkg-deb --info "$OUT_DEB"
dpkg-deb --contents "$OUT_DEB"
echo "Built DEB: ${OUT_DEB}"
