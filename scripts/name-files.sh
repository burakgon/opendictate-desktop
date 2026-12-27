#!/usr/bin/env bash
# Gives the files of a GitHub release names that say what they are for and stay the same from version
# to version, so that releases/latest/download/<name> always leads to the newest one. (The buttons
# in the readme do.) Everything that isn't mentioned here keeps the name its build gave it.
#
# Usage: scripts/name-files.sh <tag>        e.g. scripts/name-files.sh v0.6.0
#
# The release workflow runs it before scripts/latest-json.sh. Needs gh (GH_TOKEN).
set -euo pipefail

TAG=${1:?usage: scripts/name-files.sh <tag>}
REPO=${GITHUB_REPOSITORY:-$(gh repo view --json nameWithOwner -q .nameWithOwner)}
V=${TAG#v}
# A release that isn't published yet can't be asked for by its tag, but it is in the list.
RELEASE=$(gh api "repos/$REPO/releases?per_page=100" --jq ".[] | select(.tag_name == \"$TAG\") | .id" | head -1)
FILES=$(gh api "repos/$REPO/releases/$RELEASE/assets?per_page=100" --jq '.[] | "\(.id) \(.name)"')
id_of() { awk -v name="$1" '$2 == name { print $1 }' <<<"$FILES"; }

name() { # <what the build calls it> <what it is to be called>
  local from to
  from=$(id_of "$1") to=$(id_of "$2")
  if [[ -n "$from" ]]; then
    # The release is being built again, and the file of the first time is still there.
    [[ -z "$to" ]] || gh api --silent -X DELETE "repos/$REPO/releases/assets/$to"
    gh api --silent -X PATCH "repos/$REPO/releases/assets/$from" -f name="$2"
    echo "$1 is $2 now"
  elif [[ -z "$to" ]]; then
    echo "::error::$TAG has neither $1 nor $2" >&2
    exit 1
  fi
}

name "OpenDictate_${V}_aarch64.dmg" OpenDictate-Mac-Apple-Silicon.dmg
name "OpenDictate_${V}_x64.dmg" OpenDictate-Mac-Intel.dmg
name "OpenDictate_${V}_x64-setup.exe" OpenDictate-Windows.exe
name "OpenDictate_${V}_x64_en-US.msi" OpenDictate-Windows.msi
# Without the key for updates there are no signatures, and there is nothing to name.
for sig in "OpenDictate_${V}_x64-setup.exe OpenDictate-Windows.exe" "OpenDictate_${V}_x64_en-US.msi OpenDictate-Windows.msi"; do
  read -r from to <<<"$sig"
  [[ -z "$(id_of "$from.sig")" ]] || name "$from.sig" "$to.sig"
done
