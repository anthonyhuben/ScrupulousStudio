#!/usr/bin/env bash
# Backwards-compatible entry point for the Debian package and FHS tarball.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec bash "$HERE/package-linux.sh" --formats "deb tar" "$@"
