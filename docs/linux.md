# OpenDictate on Linux

[One file](https://github.com/burakgon/opendictate-desktop/releases/latest/download/OpenDictate-x86_64.AppImage) works on every distribution, on Wayland (KDE Plasma, GNOME, Hyprland, Sway and others) and on X11.

Allow it to be run (*Properties, Permissions* in your file manager) and open it. It puts itself into `~/.local/bin` and into the menu of applications, so you can delete the download, and from then on it keeps itself up to date. An AppImage that you keep in a folder of your own choice stays there.

To remove it, delete `~/.local/bin/opendictate` and `~/.local/share/applications/io.github.burakgon.OpenDictate.desktop`.

## Coming from a package

Until 0.5.3 there were packages as well. If you have one, open the AppImage once: it takes over with everything as it was. Then uninstall the package, which is called `open-dictate`, or `opendictate-desktop-bin` on Arch. (Should you ever go back to a package and miss it in the menu, delete `~/.local/share/applications/OpenDictate.desktop`, which hides it there.)

## Access to the keyboard

To type into other apps and to see a single key such as Right Ctrl, OpenDictate needs access to `/dev/uinput` and `/dev/input`. It offers to set that up: a small udev rule gives the person sitting at the computer access, at once and without logging out.

If you would rather not, choose *How keys are heard: Through the desktop* under *Settings, Dictation, More* (key combinations only, on KDE Plasma, GNOME 48 and Hyprland), or bind `opendictate toggle` in your desktop's own settings.

To set the access up by hand:

```sh
printf '%s\n' \
  'KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"' \
  'KERNEL=="event*", SUBSYSTEM=="input", TAG+="uaccess"' \
  | sudo tee /etc/udev/rules.d/70-opendictate.rules
echo uinput | sudo tee /etc/modules-load.d/opendictate-uinput.conf
sudo modprobe uinput
sudo udevadm control --reload-rules
sudo udevadm trigger --subsystem-match=input --subsystem-match=misc --action=change
```

The name of the file has to sort before `73-seat-late.rules`. Or add yourself to the `input` group and log in again.

## Calls

They are recorded with PipeWire or PulseAudio, from what goes to the default output.

## The strip is hidden behind other windows

Install `gtk-layer-shell`. GNOME on Wayland doesn't support it, and there is no strip there: sounds and notifications say the same. You can also turn it off.

## The window stays empty, or something else looks wrong

OpenDictate uses the GTK and WebKit of your system where they are current, and the ones it brings along otherwise. Start it with `OPENDICTATE_LIBRARIES=own` or `OPENDICTATE_LIBRARIES=system` to see whether the others do better, and please [tell us](https://github.com/burakgon/opendictate-desktop/issues).
