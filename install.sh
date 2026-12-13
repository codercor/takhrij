#!/usr/bin/env sh
# Offline Rust CLI & MCP installer for takhrij (macOS & Linux)
# Usage: curl -fsSL https://raw.githubusercontent.com/codercor/takhrij/main/install.sh | sh
set -eu

REPO="codercor/takhrij"
INSTALL_DIR="${TAKHRIJ_INSTALL_DIR:-$HOME/.local/bin}"
VERSION="${TAKHRIJ_VERSION:-latest}"

OS="$(uname -s)"
ARCH="$(uname -m)"

case "${OS}:${ARCH}" in
  Linux:x86_64)  TARGET="x86_64-unknown-linux-gnu" ;;
  Darwin:arm64)  TARGET="aarch64-apple-darwin" ;;
  Darwin:x86_64) TARGET="x86_64-apple-darwin" ;;
  *)
    echo "Unsupported platform: ${OS}/${ARCH}. Install from source with: cargo install takhrij-cli" >&2
    exit 1
    ;;
esac

if [ "${VERSION}" = "latest" ]; then
  TAG="$(curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)"
else
  TAG="${VERSION}"
fi

if [ -z "${TAG}" ]; then
  echo "error: failed to resolve latest release tag from GitHub" >&2
  exit 1
fi

ARCHIVE="takhrij-${TAG}-${TARGET}.tar.gz"
BASE_URL="https://github.com/${REPO}/releases/download/${TAG}"
TMPDIR="$(mktemp -d)"
trap 'rm -rf "${TMPDIR}"' EXIT

echo "Downloading takhrij ${TAG} (${TARGET})..."
curl -fsSL "${BASE_URL}/${ARCHIVE}" -o "${TMPDIR}/${ARCHIVE}"
curl -fsSL "${BASE_URL}/SHA256SUMS.txt" -o "${TMPDIR}/SHA256SUMS.txt"

echo "Verifying SHA-256 checksum..."
(
  cd "${TMPDIR}"
  EXPECTED="$(grep " ${ARCHIVE}$" SHA256SUMS.txt | awk '{print $1}')"
  if [ -z "${EXPECTED}" ]; then
    echo "error: checksum entry for ${ARCHIVE} not found in SHA256SUMS.txt" >&2
    exit 1
  fi
  if command -v sha256sum >/dev/null 2>&1; then
    ACTUAL="$(sha256sum "${ARCHIVE}" | awk '{print $1}')"
  else
    ACTUAL="$(shasum -a 256 "${ARCHIVE}" | awk '{print $1}')"
  fi
  if [ "${EXPECTED}" != "${ACTUAL}" ]; then
    echo "error: SHA-256 mismatch! expected=${EXPECTED} actual=${ACTUAL}" >&2
    exit 1
  fi
)

tar -xzf "${TMPDIR}/${ARCHIVE}" -C "${TMPDIR}"
mkdir -p "${INSTALL_DIR}"
install -m 0755 "${TMPDIR}/takhrij" "${INSTALL_DIR}/takhrij"

echo "Installed takhrij ${TAG} to ${INSTALL_DIR}/takhrij"
case ":${PATH}:" in
  *":${INSTALL_DIR}:"*) ;;
  *) echo "Add ${INSTALL_DIR} to your PATH: export PATH=\"${INSTALL_DIR}:\$PATH\"" ;;
esac
"${INSTALL_DIR}/takhrij" stats
