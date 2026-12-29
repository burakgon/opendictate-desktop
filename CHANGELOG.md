# Changelog

All notable changes to OpenDictate are documented here.

## [0.8.0] - 2026-12-29

### Dictation
- Music and videos stay out of your text. If a video plays while you dictate, it plays on, and is left out. The same goes for commands, and for the words you see while you speak.
- On a Mac you have to allow it once, unless you have already recorded a call. It needs macOS 14.4 or later. On Linux it needs `parec`, from the package pulseaudio-utils or libpulse.
- If you would rather have silence, your computer can be muted while you speak. You choose on *Home*, under *Hears you*. In a call, or while a meeting is recorded, it is never muted.
- Meetings are recorded as before: everybody is heard, in the room and on the computer.

## [0.7.0] - 2026-12-28

### The window
- The window is new. *Home* shows what OpenDictate does, and lets you try it. *Meetings*, *Commands* and *Words* each have a page of their own.
- The models stand where they are used, next to each other: who hears you, and who writes. A click changes them.
- *Settings* is a small window with four pages. What belongs to dictation, commands or meetings is on their pages now.

### Dictation
- The words appear in the strip while you speak. That takes a speech model on your computer. With an online model you can switch it on, but then what you say is sent and paid for twice.
- It sounds right for where you type: proper in e-mails, relaxed in chats, or as you like it in any app. You find that under *Words*. If you have used OpenDictate before, it goes on writing the way you speak until you change that.
- Correct a name after it was typed, and it is spelled right from then on. The strip says so, and you can undo it. In other apps this works on a Mac, everywhere in the transcripts of your meetings.
- Go back to an older dictation: hear it, have it written down by another model, and keep the better text. The sound stays on your computer for 7 days. You can change that, or switch it off, on *Home*.

### Meetings
- Save meetings as PDF, Word, text, Markdown or subtitles, one or many at once. You choose what goes in, and see what it looks like.
- Save the sound of a meeting as a file.
- Drop recordings anywhere on the window, as many as you like. They are written down one after the other.
- Correct what was misheard, right in the transcript.
- Read the transcript in another language, or in both.
- Deleted meetings can be brought back for 30 days.
- Select several meetings or dictations, and copy, save or delete them together.
- Ask about your meetings on their page. Search only searches now.

## [0.6.1] - 2026-12-28

### Fixed
- The time of day is written the way it is on the rest of your computer: 10:09 PM, or 22:09. In 0.6.0 everybody got the second one.

## [0.6.0] - 2026-12-28

### Commands
- While you hold the key for a command, the moon in the strip turns into a star. The strip asks what you want and says what is about to happen: whether the text you selected is changed, or something new is written.

### Meetings
- There is nothing to choose before you record. One button records your microphone and what your computer plays, and OpenDictate finds out by itself whether it is a call or people around a table.
- The summary suits the meeting: OpenDictate recognizes stand-ups, one-on-ones, client calls, interviews and others. You see the type below the title, and can change it there.

### Updates
- OpenDictate keeps itself up to date. New versions come in the background and are installed while you aren't using it. If you would rather do it yourself, switch that off under *Settings, About*.
- *About* is a page of its own. It shows how far an update is, what is new in it, and what was new in every version before.

### Linux
- There is one file for every distribution now, and it updates itself. Make it executable and open it: it puts itself where your other programs are, and into the menu.
- If you have the `.deb`, the `.rpm` or the package for Arch, open the new file once. It takes over with everything as it was, and you can uninstall the package, which won't get any more updates.
- The window is smooth on NVIDIA graphics cards. It managed only a few frames a second there.

### Changed
- You choose the model and how much it thinks in one menu.
- The strip shows a long text only while you have to wait anyway. Once it is typed, you read it where it was typed.
- OpenDictate has a new icon: the moon you know from the strip, sharp at every size.
- The one in the menu bar, the taskbar and the panel is new as well. It follows light and dark, and turns red while a microphone is on. On Linux a click on it opens the window.
- Calmer surfaces in the window, without visible bands in the colours.
- The installer for Windows says what it does in plain words, and goes on by itself when it is done.
- The first start is dark in the light theme as well, and the window opens from its last button.
- A model that is still downloading is shown as just that, and not as something that went wrong.

### Fixed
- On a Mac, *Login Items* in System Settings showed a person's name, as if somebody were at work in the background. Now it says OpenDictate.
- When a meeting is transcribed again and that fails, you keep the transcript and the summary you have.
- Something to do can be yours in a meeting where you only listened. You weren't among the people to choose from.
- With the history switched off, the *Dictation* page showed what you had just said until you left it.
- On Linux you can answer when OpenDictate asks whether to record a call: the question comes with a button.
- On some Linux computers the window was black or didn't appear: in virtual machines, on X11 with an NVIDIA graphics card, and on very small systems.
- On Windows a meeting around a table was taken for a call when another app was using the microphone, and then everybody's words were put down as yours.
- On Windows the icon was missing after some logins.

## [0.5.3] - 2026-12-27

### Fixed
- On a Mac in dark mode, the light that flies to your words was hard to see on white web pages. Now it is blue on light pages and silver on dark ones, whatever your Mac looks like.
- When you dictate on the *Dictation* page for the first time, the page stays where it is. It moved down just when the light arrived, so the light landed above your words.

## [0.5.2] - 2026-12-27

### Fixed
- On a Mac, you now see your words fly to where they are typed, in Notes, TextEdit, Safari and Terminal, for example. OpenDictate often didn't find the place before, and then the strip only ended with its tick. That is still so in apps that don't say where the text is, such as Chrome and Firefox.
- When a Mac is very busy, the strip no longer falls behind what is happening.

## [0.5.1] - 2026-12-27

### Fixed
- On Windows a terminal window opened beside OpenDictate, and closing it closed OpenDictate, too. It is gone.
- As long as OpenDictate isn't allowed to type, what you say in the first start or on the *Dictation* page appears there all the same. It was only copied before.

## [0.5.0] - 2026-12-27

### Design
- A new window, simpler and calmer: neutral surfaces, light or dark, and colour only where it says something. Every voice has its own, blue is what is chosen or due soon, and red is a recording.
- Every meeting has a moon of thin lines, in the colours of those who talked. It fills while you record, and speaks along while you play it.
- A new strip at the edge of the screen. It shows your voice while you dictate, and when you are done, your voice turns into your words: what was too much falls out, the rest is put right, and the text is typed. On a Mac you see it fly to your cursor, in apps that say where that is. None of this makes you wait: the text is typed at once.
- A new first start: choose where speech becomes text, on your computer or online, and try it on the spot.
- The settings are six pages instead of seven. Models on your computer and online ones stand side by side, and the page says where your sound and your words go.

### Questions about all your meetings
- Press ⌘K, or Ctrl+K, and ask: "What did we decide about the price?" The answer comes from all your meetings, and says in which one it was said, and when. The same field finds meetings by what was said in them.

### Changed
- ⌘F, or Ctrl+F, finds on the page you are reading. Everything else is found with ⌘K.
- A key for an online service is tried before it is kept, so a wrong one is noticed at once.
- When a recording begins, the strip reminds you to let everyone know, and one click opens the meeting.
- On Windows and Linux the strip comes up on the screen you are working on. On Wayland it no longer covers the panels of the desktop.
- On a Mac, VoiceOver can read the strip.

### Fixed
- The window fits on small screens, and on those where large text is chosen. Part of it could lie outside before.
- On Linux desktops without a compositor the strip no longer stands in a black box.
- When you cancel a dictation while the one before it is still being written, the strip goes on with that one. It said "Cancelled" until then, as if both were lost.

## [0.4.1] - 2026-12-25

### Fixed
- The AppImage on current systems: pages open in the browser again, the sign-in with ChatGPT among them, and the buttons that permit shortcuts and pasting and that open GNOME's shortcuts do what they say. After an update OpenDictate starts by itself, on Ubuntu 26.04 too. (Not after this one yet: there, open it yourself once.)

## [0.4.0] - 2026-12-25

### Speech models on your computer
- Dictations and meetings can be written down on your own computer: without an account, a key or the internet, and without the sound ever leaving it. Choose a model under *Settings, Models*. It is downloaded once, tried out, and used from then on.
- There are five to choose from, from 270 MB to 1.2 GB: Whisper Large v3 Turbo, Whisper Large v3, Whisper Small, Cohere Transcribe 2 Nano and Parakeet Ultra. OpenDictate looks at what your computer has and recommends one.
- For meetings a second, small model tells the voices apart.
- They run on the graphics chip, through Metal on Macs with Apple silicon and through Vulkan on Windows and Linux, or on the processor where there is none.

### Design
- A new window. On a Mac the controls are of Liquid Glass and the sidebar lets the desktop shine through. On Windows and Linux it looks like it belongs there: Mica on Windows 11, the measures and buttons of GNOME on Linux.
- Every voice has a colour. The recording, the transcript and the list of your meetings show who spoke when.
- What is to do stands beside the summary, person by person. Click a point to read who said it in which words, and to hear it.
- The settings are in order: seven pages, each about one thing, with a search through all of them. What hardly anybody needs is at the end of each page.
- A new strip at the edge of the screen, on a Mac of glass as well, and a rounder icon.

### Changed
- How much a model thinks is set beside the model, and for each job: cleaning up, commands and summaries. Your setting is kept.
- The language you speak is chosen in one place, for dictations and for meetings. Meetings can still have another one.
- On a Mac, a recording that could not be written down can be tried again right from the strip.
- A summary is no longer a must. Choose *Nobody* for it, and meetings are written down, and that is all.
- `opendictate show` also opens `shortcuts`, `microphone` and `general`.

### Fixed
- What you type right before you close the window or quit is kept.
- When you play what stands behind a point of a summary, it stops where that person stops. Sometimes it went on into what was said minutes later.
- On Windows an update could stop halfway and leave OpenDictate closed, because a virus scanner, or Windows itself, was just reading the program.
- The `.rpm` can be installed on openSUSE, too.

## [0.3.1] - 2026-12-25

### Fixed
- When OpenDictate was closed while it was still reading a recording you had opened, that recording disappeared from the list. Now the file is read again at the next start.
- A change that could not be saved, because the disk was full for example, counted as saved when you tried it again. Now OpenDictate says so and keeps trying until it succeeds. The same goes for signing in and out of ChatGPT.
- When the disk was full at the end of a recording, the meeting got no summary. Now it waits for room and goes on by itself.
- What you say in the first moment of a call, while the computer's sound is still being opened, is recorded too.
- *Cancel* also ends a sign-in with ChatGPT that you have already confirmed in the browser.
- When somebody talks for long, the later passages of the transcript can be given to someone else, too: point at one, and the name appears next to it.
- When a model can't say which passage shows a point of the summary, the second pass looks for it. If there is none, the summary says "no source", or "notes" if the point comes from what you wrote down yourself.
- An update waits until your question about a meeting has been answered.

## [0.3.0] - 2026-12-25

### Meetings
- OpenDictate records meetings and writes down what came out of them: an overview, the decisions, what is to do, by whom and by when, the topics and the open questions.
- **Calls** are recorded from the computer's sound and your microphone, whatever app they take place in; no bot joins. What comes out of the loudspeakers and back into the microphone is recognised and left out. **Meetings in the room** need one microphone. **Recordings** you already have, sound or video, can be opened too.
- Voices are told apart and stay the same person throughout. Names are taken from the conversation where someone introduces themselves; name a voice yourself and it is right everywhere.
- Every point of a summary shows when it was said, and plays the passage when you click it. A second pass compares the draft with the transcript and corrects it.
- Everything can be edited. Ask questions about a meeting, have a follow-up e-mail written, search all meetings at once, copy, save as Markdown, or keep a folder of Markdown files up to date.
- Templates for team meetings, one-on-ones, stand-ups, client calls, interviews, talks and brainstorming, and your own.
- A recording survives a crash, a lost connection and a change of headset. It ends by itself after 15 minutes without a word.
- On macOS, OpenDictate can ask whether to record when a call begins (off at first). Recording calls needs macOS 14.4 or later; on Linux it needs `parec`, from `pulseaudio-utils`.
- `opendictate meeting [call|room|stop|pause|resume|mute|unmute]`, the same as `opendictate://` URLs, a shortcut of your choice, and entries in the tray and app menus.

### ChatGPT
- Sign in with ChatGPT and let your Plus or Pro plan clean up dictations, carry out commands and write summaries, without an API key. Turning speech into text isn't part of the plan and still needs a provider.

### Design
- A new window, a new strip at the edge of the screen, a new icon. Light and dark, following the system.
- What is dictated, meetings and settings are one step away, and the settings explain themselves in plain words. The setup at the first start is shorter.
- When something goes wrong, OpenDictate says what happened and what to do about it instead of quoting status codes.

### Changed
- New suggestions for models, by what we measured. The models you chose are kept.
- OpenAI shuts down `whisper-1` and the `gpt-4o` models for speech on 26 February 2027, and Mistral `voxtral-mini-latest` on 30 April. If you use one of them, OpenDictate goes on with its successor from then on.
- An update that you start is installed as soon as nothing is being recorded or written.
- On a Mac, OpenDictate now needs macOS 12.3. On older ones the settings could not be saved.
- When a dictation could not be cleaned up, it is typed as you said it, as before, and the strip now says why.

### Fixed
- Your list of names and terms had no effect on speech recognition through OpenRouter. It is now passed on to every model that takes one.
- When a model stopped half-way, the selected text was replaced by half an answer. Now it stays as it is, and you are told.
- With a key from Anthropic, every request to a current Claude model was sent twice.
- On a Mac, a microphone chosen in the settings stayed switched on after a dictation.

## [0.2.5] - 2026-12-01

### Fixed
- Linux terminal detection now also reads installed `.desktop` entries with the `TerminalEmulator` category (matching both desktop ID and `StartupWMClass`) and recognizes Rex Rune (`dev.shuv.rex-rune`). Terminals not on the built-in list now receive `Ctrl+Shift+V` and `Ctrl+Shift+C` instead of `Ctrl+V` and `Ctrl+C`, so CLI tools such as `agy` no longer receive a raw `Ctrl+V`.

## [0.2.4] - 2026-11-10

### Changed
- *Check now* (under *Settings → Interface*) answers in its own row instead of in a notification that disappeared after three seconds. If a newer version exists, the row says so and its button becomes *Update & restart*; the download progress — and the reason, should the installation fail — appear in the same place.

### Fixed
- A check that could not reach GitHub no longer claims "You're on the latest version": it says that GitHub could not be reached. A newer version that was already found stays on offer.

## [0.2.3] - 2026-11-10

### Added
- The menu bar icon (the system tray icon on Linux and Windows) is optional: turn it off under *Settings → Interface*. OpenDictate keeps running and your shortcuts keep working; opening OpenDictate again — from Spotlight, Finder or your app launcher — brings its window back. On Linux and Windows, where the tray menu was the only way to quit, Settings shows a *Quit* button while the icon is hidden.

### Fixed
- A possible freeze when a new version was found just as settings were being saved.

## [0.2.2] - 2026-11-01

### macOS
- Signed with a Developer ID and notarized by Apple: OpenDictate opens without the "unidentified developer" warning, and macOS now keeps its Accessibility and microphone permissions across updates. Coming from 0.2.1 or earlier (unsigned), allow OpenDictate under *Accessibility* once more after this update.

## [0.2.1] - 2026-11-01

### Changed
- Claude Haiku 5.5 (`anthropic/claude-haiku-5.5` on OpenRouter) is the default model for smart formatting and voice commands, and the first suggestion in the model pickers. Models you already chose are kept.

### Fixed
- Links in the app window did nothing: *Get a key* on the provider pages and in the setup, *What's new* on the update banner and the GitHub button.
- Drop-down lists such as the model and language pickers were partly hidden behind the next section of the page, which also caught the clicks meant for them.

## [0.2.0] - 2026-11-01

### Updates
- OpenDictate updates itself: once a day it looks at the latest GitHub release, and on macOS, Windows and the Linux AppImage one click downloads the update, checks its signature, installs it and restarts. Also from the tray / menu bar menu, and *Settings → Interface → Check now*. Other packages (deb, rpm, AUR) link to the release page.

### macOS
- OpenDictate is now a native menu bar app: no Dock icon until its window is opened, a monochrome menu bar icon that follows light and dark menu bars, a standard app menu (⌘, ⌘W, ⌘Q, Edit menu for text fields) and the window with native traffic lights, corners and shadow. Clicking the app in Finder or Spotlight opens the window.
- The overlay is a native HUD (AppKit and Core Animation) instead of a web view: it never takes keyboard focus, floats above full-screen apps and on every Space, survives "Hide OpenDictate", and follows the screen you are working on.
- Single-key shortcuts: Right ⌘ (the new default: tap to dictate, hold or double-tap for a command), Right ⌥, fn, or a mouse side button. Key combinations keep using system hotkeys, so they also work in secure text fields. Esc cancels, and is only grabbed while OpenDictate is busy.
- Pasting uses the keyboard layout you type with (Dvorak, AZERTY, …) and modifier keys you still hold no longer turn ⌘V into another shortcut.
- The clipboard is restored with everything that was on it — images, files, rich text — and left alone if another app changed it in the meantime.
- The selected text is read through the accessibility API when the app supports it, without pressing ⌘C or touching the clipboard.
- Permissions: a macOS permissions section in Settings and in the first-run setup, with live status and one-click prompts for Accessibility and the microphone; OpenDictate no longer asks for Accessibility the moment it starts, and explains a missing microphone permission instead of recording silence.
- `opendictate://` URLs (toggle, command, action/<id>, show/<page>, …) for Shortcuts, Raycast, Alfred and scripts.
- Lighter: about 20 MB of memory in the background (no web view at all until the window is opened, and its content process is released when it is closed), UI sounds through NSSound, no App Nap delays while dictating.
- The app bundle is ad-hoc signed as a whole with the hardened runtime and the microphone entitlement.
- `npm run release:mac` builds a universal app and DMG, signed with a Developer ID and notarized when the credentials are
  available; GitHub releases do the same once the signing secrets are set (see CONTRIBUTING.md).

### Fixed
- The onboarding no longer jumps back to the start after granting Linux permissions on the permissions step.

## [0.1.1] - 2026-10-28

### Added
- Optionally pause music and videos (MPRIS players) while recording, and resume them afterwards.
- "Update available" banner from a once-a-day check of the latest GitHub release (can be turned off).
- Desktop notifications for errors when the overlay is turned off or unavailable.
- Clear message when the microphone delivers digital silence (muted or wrong input).

### Changed
- Rate-limited (429) and transient upstream errors are retried automatically with backoff.
- The main window is created on first use: OpenDictate started in the tray (e.g. at login) no longer loads it, saving ~200 MB of memory.

## [0.1.0] - 2026-10-28

First public release.

### Dictation
- Tap your hotkey to dictate into any application; tap again to insert the text at the cursor.
- Hold the hotkey (or double-tap it) to speak a **voice command** that rewrites the selected text, or writes new text when nothing is selected.
- **Smart formatting** (optional): punctuation, filler-word removal and spoken formatting such as "new paragraph", bullet lists, "make that bold", "put this in a table" and "scratch that", in any language.
- **Command word**: start a dictation with a word of your choice ("Jarvis, make this formal") to run it as a command.
- **Quick actions** for the selected text (Fix grammar, Make formal, Translate to English, …) from the tray, the app or the CLI.
- Keep talking while the previous dictation is processed; results are inserted in order.
- Failed transcriptions keep the recording so it can be retried.

### Models
- OpenRouter, OpenAI, Groq, Mistral, Google Gemini, Anthropic and any OpenAI-compatible server (local Whisper servers, Ollama, LM Studio, vLLM).
- Live model catalogues with recommended picks and token prices; models are asked not to "think" for snappy answers, stepping up automatically when reasoning is mandatory.

### Desktop integration
- Floating overlay with a live waveform; a true layer-shell surface on Wayland that never steals focus.
- Linux hotkeys through evdev (any key, including a lone Right Ctrl, mouse side buttons and the Copilot key) or the XDG GlobalShortcuts portal; native shortcuts on macOS and Windows.
- Terminal-aware pasting (Ctrl+Shift+V) on KDE Plasma, Hyprland, Sway and X11.
- Clipboard restored after pasting; transient clipboard contents hidden from clipboard managers.
- One-click Linux permission setup (no log-out needed), tray menu, history with search, usage stats, and a scriptable CLI.
