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
<table>
  <tr><th align="left">Mac</th><td><a href="$FILES/OpenDictate-Mac-Apple-Silicon.dmg">Apple silicon</a>, or <a href="$FILES/OpenDictate-Mac-Intel.dmg">Intel</a></td></tr>
  <tr><th align="left">Windows</th><td><a href="$FILES/OpenDictate-Windows.exe">Installer</a></td></tr>
  <tr><th align="left">Linux</th><td><a href="$FILES/OpenDictate-x86_64.AppImage">AppImage</a>, for every distribution</td></tr>
</table>

If you have OpenDictate already, it updates itself. [How to install it]($HOME_PAGE#installing)

${NEW:-See the [changelog]($HOME_PAGE/blob/main/CHANGELOG.md).}
PAGE
