#!/usr/bin/env bash
# Makes the one file there is for Linux, out of what `tauri build --bundles appimage` leaves behind.
#
# Usage: packaging/linux/appimage.sh [--debug]
#   → src-tauri/target/<profile>/bundle/OpenDictate-x86_64.AppImage, and its signature when there is a key
#
# What is different from Tauri's own:
# - It works with the GTK and WebKit of the computer where they are current (see AppRun). Tauri's always takes those it
#   brings along, which are as old as the system it is built on and don't know every graphics chip.
# - It brings along what plays the sound of a meeting, what records the others in a call, and what puts the strip at the
#   edge of the screen on Wayland.
# - Its name stays the same, because what is in it doesn't: it updates itself.
#
# Needs what is in needs.txt.
set -euo pipefail

cd "$(dirname "$0")/../.."
here=$PWD/packaging/linux
profile=release
[[ "${1:-}" == --debug ]] && profile=debug
bundle=$PWD/src-tauri/target/$profile/bundle
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
say() { printf '\033[1m==> %s\033[0m\n' "$*"; }
# Takes a file of this system along.
brought=()
bring() {
  cp -L "$1" "$2"
  brought+=("$1")
}
# Which package it belongs to. Debian's know their files by where they were before /lib became /usr/lib.
package_of() {
  local path
  for path in "$1" "$(readlink -f "$1")" "/usr$1" "${1#/usr}"; do
    if dpkg-query -S "$path" 2>/dev/null | cut -d : -f 1; then return; fi
  done
  echo "Nobody knows where $1 is from" >&2
  return 1
}

app=$work/OpenDictate.AppDir
lib=$app/usr/lib
own=$lib/OpenDictate
cp -a "$bundle/appimage/OpenDictate.AppDir" "$app"
mkdir -p "$own" "$lib/gstreamer-1.0" "$app/usr/share/opendictate"

# Tauri brings them along because the icon in the tray needs them where it is made with Tauri: on a Mac and on Windows.
rm -f "$lib"/libayatana-*.so* "$lib"/libdbusmenu-*.so*

say "the engine and its libraries"
# They are nobody else's business.
for file in src-tauri/engine-libs/*; do
  rm -f "$lib/$(basename "$file")"
  cp -a "$file" "$own/"
done
patchelf --set-rpath '$ORIGIN/../lib/OpenDictate' "$app/usr/bin/opendictate-engine"
# Where OpenDictate itself finds its libraries, AppRun decides.
patchelf --remove-rpath "$app/usr/bin/opendictate"

say "gtk-layer-shell"
LAYER_SHELL=0.10.1
LAYER_SHELL_SHA256=88c3a3e0a5300532f3d368d5df64838a87f1fb85273f22d41df0a6b8d0ec59c6
curl -fsSL --retry 5 --retry-all-errors -o "$work/layer-shell.tar.gz" "https://github.com/wmww/gtk-layer-shell/archive/refs/tags/v$LAYER_SHELL.tar.gz"
echo "$LAYER_SHELL_SHA256  $work/layer-shell.tar.gz" | sha256sum --check --quiet
mkdir "$work/layer-shell"
tar -xzf "$work/layer-shell.tar.gz" -C "$work/layer-shell" --strip-components=1
meson setup "$work/layer-shell/build" "$work/layer-shell" --buildtype=release -Dintrospection=false -Dvapi=false >/dev/null
ninja -C "$work/layer-shell/build" --quiet
install -s -m 755 "$work/layer-shell/build/src/libgtk-layer-shell.so.0" "$own/libgtk-layer-shell.so.0"
mkdir -p "$app/usr/share/doc/gtk-layer-shell"
cp "$work"/layer-shell/LICENSE* "$app/usr/share/doc/gtk-layer-shell/"

say "GStreamer's parts for sound"
plugins=$(dirname "$(ldconfig -p | awk '/libgstreamer-1\.0\.so\.0 .*x86-64/ && !p { p = $NF } END { print p }')")/gstreamer-1.0
parts=(coreelements typefindfunctions playback app audioconvert audioresample volume audioparsers flac audiofx autodetect pulseaudio alsa)
for part in "${parts[@]}"; do
  for name in "libgst$part.so" "libgst${part}_1.0.so"; do
    if [[ -e "$plugins/$name" ]]; then bring "$plugins/$name" "$lib/gstreamer-1.0/"; fi
  done
  compgen -G "$lib/gstreamer-1.0/libgst$part*" >/dev/null || { echo "GStreamer has no $part here" >&2; exit 1; }
done

say "small programs that not every distribution has"
for name in pactl parec xprop; do
  bring "$(command -v $name)" "$own/$name"
done

# What all of these need and isn't here yet, except for what every computer has.
everywhere='^(ld-linux.*|lib(c|m|dl|rt|pthread|resolv|util|stdc\+\+|gcc_s|asound|X11|X11-xcb|xcb|drm|gbm|GL|EGL|GLX|GLdispatch|OpenGL|wayland-client|z|expat|fontconfig|freetype|harfbuzz|fribidi|uuid|com_err|p11-kit|gpg-error|usb-1\.0))\.so.*$'
for file in "$lib"/gstreamer-1.0/*.so "$own"/{pactl,parec,xprop}; do
  while read -r name path; do
    [[ -e "$lib/$name" || "$name" =~ $everywhere ]] || bring "$path" "$lib/$name"
  done < <(ldd "$file" | awk '$2 == "=>" && $3 ~ /^\// { print $1, $3 }')
  patchelf --set-rpath '$ORIGIN/..' "$file"
done
# Debian has the second half of PulseAudio's library in a folder of its own, where it isn't any more.
for file in "$lib"/libpulse*.so* "$lib"/libsndfile.so*; do
  if [[ -e "$file" ]]; then patchelf --set-rpath '$ORIGIN' "$file"; fi
done

say "what nearly every computer has"
# Its own are the better ones. Each of these is in a folder of its own, so that AppRun can take those that are missing.
for name in libasound.so.2 libcom_err.so.2 libexpat.so.1 libfontconfig.so.1 libfreetype.so.6 libfribidi.so.0 libgmp.so.10 libgpg-error.so.0 libharfbuzz.so.0 libz.so.1; do
  if [[ -e "$lib/$name" ]]; then continue; fi
  mkdir -p "$lib/spare/$name"
  bring "$(ldconfig -p | awk -v n="$name" '$1 == n && /x86-64/ && !p { p = $NF } END { print p }')" "$lib/spare/$name/"
done
# WebKit draws with libGLESv2, which only works with the rest of the graphics libraries when it is of their very version.
# So this one is empty and says that everything is in libGL, which every computer has and which knows the same functions.
gles=$lib/spare/libGLESv2.so.2/libGLESv2.so.2
mkdir -p "$(dirname "$gles")"
cc -shared -nostdlib -Wl,-soname,libGLESv2.so.2 -o "$gles" -x c /dev/null
patchelf --add-needed libGL.so.1 "$gles"

say "who made them, and under which licence"
# Tauri has done that for what it brings along.
for file in "${brought[@]}"; do
  package=$(package_of "$file")
  mkdir -p "$app/usr/share/doc/$package"
  cp -L "/usr/share/doc/$package/copyright" "$app/usr/share/doc/$package/"
done

say "how it starts"
webkit=$(pkg-config --modversion webkit2gtk-4.1)
rm -rf "$app/apprun-hooks" "$app/AppRun" "$app/AppRun.wrapped"
sed "s/@WEBKIT@/${webkit%.*}/" "$here/AppRun" >"$app/AppRun"
chmod 755 "$app/AppRun"
version=$(node -p 'require("./src-tauri/tauri.conf.json").version')
echo "$version" >"$app/usr/share/opendictate/version"

say "whether everything is there"
missing=$(for file in "$app/usr/bin/opendictate" "$lib"/*.so* "$lib"/gstreamer-1.0/*.so "$own"/libgtk-layer-shell.so.0; do
  LD_LIBRARY_PATH="$lib" ldd "$file" 2>/dev/null | awk -v f="$(basename "$file")" '/not found/ { print f " needs " $1 }'
done | sort -u)
[[ -z "$missing" ]] || { echo "$missing" >&2; exit 1; }
for name in pactl parec; do
  env -u LD_LIBRARY_PATH "$own/$name" --version >/dev/null || exit 1
done
for libraries in own system; do
  said=$(OPENDICTATE_LIBRARIES=$libraries APPDIR=$app "$app/AppRun" --version)
  [[ "$said" == "opendictate $version" ]] || { echo "With its $libraries libraries it says: $said" >&2; exit 1; }
done

say "one file"
# The program at the beginning of an AppImage, which makes what follows it a folder: Tauri has just brought the current one.
theirs=$(ls "$bundle"/appimage/*.AppImage)
image=$bundle/OpenDictate-x86_64.AppImage
rm -f "$image" "$image.sig"
head -c "$("$theirs" --appimage-offset)" "$theirs" >"$image"
mksquashfs "$app" "$work/files" -root-owned -noappend -no-progress -quiet -comp zstd -Xcompression-level 19 -b 256K
cat "$work/files" >>"$image"
chmod 755 "$image"
if [[ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]]; then
  npx tauri signer sign --app-version "$version" "$image" >/dev/null
fi
ls -lh "$image"*
