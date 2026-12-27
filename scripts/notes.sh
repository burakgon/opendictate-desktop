#!/usr/bin/env bash
# What is new in a version: its section of CHANGELOG.md, without the heading.
#
# Usage: scripts/notes.sh <version>        e.g. scripts/notes.sh 0.6.0
set -euo pipefail

awk -v v="${1:?usage: scripts/notes.sh <version>}" '
  index($0, "## [" v "]") == 1 { on = 1; next }
  on && /^## \[/ { exit }
  on && (NF || begun) { begun = 1; print }
' "$(dirname "$0")/../CHANGELOG.md"
