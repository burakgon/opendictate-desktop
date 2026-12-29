# Questions

## I hear the sounds, but no text appears

OpenDictate pastes with <kbd>Ctrl</kbd>+<kbd>V</kbd>, or <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>V</kbd> where it sees a terminal (on KDE Plasma, Hyprland, Sway and X11; GNOME on Wayland doesn't tell which window is in front). If an app needs something else, choose a fixed shortcut on *Home*, under *Types it*: <kbd>Shift</kbd>+<kbd>Insert</kbd> works nearly everywhere on Linux. If pasting isn't possible at all, the text is on your clipboard.

## How does it read what I selected?

Where an app offers it, through the accessibility interface of macOS. Otherwise it presses the shortcut for copying, reads the result and puts your clipboard back. On Linux it can use the primary selection instead.

## Can I use another key?

Yes, under *Settings, Shortcuts*. For keys that can't be held, like the Copilot key, tap twice instead of holding.

## I don't see my words fly to my cursor

That happens on a Mac, in apps that say where the text is, such as Notes, Safari and Terminal. Chrome and Firefox don't. Everywhere else the strip ends with a tick, and the text is typed just as quickly.

## Where do the words come from that I see while I speak?

From a small speech model on your computer, if there is one. What is typed in the end is written by the model you chose. If you only use an online model, no words are shown, because everything you say would have to be sent and paid for twice. You can switch that on all the same, on *Home* under *Hears you*.

## A video plays while I dictate. Does it end up in my text?

No, it is left out. While you dictate, OpenDictate also listens to what your computer plays, and takes that out of what the microphone hears. Nothing of it is kept or sent. On a Mac you have to allow it once, and it needs macOS 14.4 or later. On Linux it needs `parec`, from the package pulseaudio-utils or libpulse. If the video is as loud as you are, a word of it may still slip through now and then.

If OpenDictate hears nobody but the video, it types nothing. Should it be wrong about that, choose *Retry Last Dictation* in its menu: then everything the microphone heard is written down.

If you would rather have silence, choose *Mute while I speak* on *Home*, under *Hears you*. The computer is muted only while you speak, and never in a call.

Only dictations and commands are treated like that. In a meeting everybody is heard, in the room and on the computer.

## How does it learn from my corrections?

If you correct a name in a transcript, it is on the page *Words* from then on, and is spelled right everywhere. On a Mac that also works in other apps, if they let OpenDictate read the field you dictated into: it looks at that field for a short while, only at the text it typed itself, and nothing of it leaves your computer. You can switch it off on the page *Words*.

## Can I hear again what I dictated?

Yes. The sound of your dictations stays on your computer for a week. Click a dictation on *Home* to hear it, or to have it written down by another model. How long it is kept, if at all, is up to you.

## I deleted a meeting by mistake

Deleted meetings stay below the list of meetings for 30 days, under *Recently deleted*.

## Whisper writes "Thank you." although I said nothing

Whisper does that with silence. OpenDictate skips silent recordings and filters the most common of these phrases. Other models don't do it.

## Something looks wrong on Linux

[OpenDictate on Linux](linux.md) says what to try.
