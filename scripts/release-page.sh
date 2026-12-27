#!/usr/bin/env bash
# The text of a release on GitHub: what to download, and what is new.
#
# Usage: scripts/release-page.sh <tag>        e.g. scripts/release-page.sh v0.6.0
set -euo pipefail

TAG=${1:?usage: scripts/release-page.sh <tag>}
HOME_PAGE="https://github.com/${GITHUB_REPOSITORY:-burakgon/opendictate-desktop}"
FILES="$HOME_PAGE/releases/download/$TAG"
NEW=$("$(dirname "$0")/notes.sh" "${TAG#v}")

cat <<PAGE
| | |
| --- | --- |
| **Mac** | [Apple silicon]($FILES/OpenDictate-Mac-Apple-Silicon.dmg), or [Intel]($FILES/OpenDictate-Mac-Intel.dmg) |
| **Windows** | [Installer]($FILES/OpenDictate-Windows.exe) |
| **Linux** | [AppImage]($FILES/OpenDictate-x86_64.AppImage), for every distribution |

If you have OpenDictate already, it updates itself. [How to install it]($HOME_PAGE#installing)

${NEW:-See the [changelog]($HOME_PAGE/blob/main/CHANGELOG.md).}
PAGE
