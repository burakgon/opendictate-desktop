# Questions

## I hear the sounds, but no text appears

OpenDictate pastes with <kbd>Ctrl</kbd>+<kbd>V</kbd>, or <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>V</kbd> where it sees a terminal (on KDE Plasma, Hyprland, Sway and X11; GNOME on Wayland doesn't tell which window is in front). If an app needs something else, choose a fixed shortcut under *Settings, Dictation, More*: <kbd>Shift</kbd>+<kbd>Insert</kbd> works nearly everywhere on Linux. If pasting isn't possible at all, the text is on your clipboard.

## How does it read what I selected?

Where an app offers it, through the accessibility interface of macOS. Otherwise it presses the shortcut for copying, reads the result and puts your clipboard back. On Linux it can use the primary selection instead.

## Can I use another key?

Yes, under *Settings, Dictation*. For keys that can't be held, like the Copilot key, tap twice instead of holding.

## I don't see my words fly to my cursor

That happens on a Mac, in apps that say where the text is, such as Notes, Safari and Terminal. Chrome and Firefox don't. Everywhere else the strip ends with a tick, and the text is typed just as quickly.

## Whisper writes "Thank you." although I said nothing

Whisper does that with silence. OpenDictate skips silent recordings and filters the most common of these phrases. Other models don't do it.

## Something looks wrong on Linux

[OpenDictate on Linux](linux.md) says what to try.
