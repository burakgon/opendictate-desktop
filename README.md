<img src="assets/logo.svg" width="72" alt="" />

# OpenDictate

Type by talking, in any app. And when you meet, get back what was decided, who does what, and by when.

OpenDictate is a small open-source app for macOS, Linux and Windows. It has no server and wants no account of you. What you say can be written down on your own computer, without the internet. For the rest it works with the ChatGPT plan you may already pay for, with an API key of your own, or with a model on your own computer as well.

**[Download](https://github.com/burakgon/opendictate-desktop/releases/latest)** &nbsp; [Meetings](#meetings) &nbsp; [Dictation](#dictation) &nbsp; [Models](#models-and-what-they-cost) &nbsp; [Installing](#installing) &nbsp; [Privacy](#privacy) &nbsp; [Changes](CHANGELOG.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/meeting-dark.png" />
  <img src="docs/meeting.png" alt="A meeting in OpenDictate: what came out of it, what is to do, by whom and by when, and the decisions. Every voice has a colour, and every point leads to the moment it was said." />
</picture>

## Meetings

Press **Record meeting**. There is nothing to choose: whether it is a call or people around a table shows by itself.

- **A call.** Zoom, Meet, Teams, a browser tab: whatever the computer plays, next to your microphone. No bot joins the call. If the others also come out of your loudspeakers and back into the microphone, that echo is recognised and left out.
- **People around a table.** One microphone is enough. Voices are told apart and stay the same person from the first minute to the last. If colleagues sit next to you during a call, say so in the menu of the meeting, and they are told apart too.
- **A recording** you already have, sound or video. Open it with the **+** above the list.

What is said is written down while you talk, and you can take notes next to it. After you stop, the summary follows:

- **What came out of it**, in two to four sentences, then the decisions, what is to do, by whom and by when, the topics, and the questions that stayed open.
- **Where it comes from.** Next to every point is when it was said. Click it to read the passage, and to hear it. The summary is written in two passes: the second one compares the first with the transcript and corrects what is wrong, missing, or more certain than it was in the meeting. A point that comes from your notes says so, and so does one for which the model can't name a passage.
- **Who spoke when, at a glance.** Every voice has a colour, in the transcript, in the recording, and in the small moon that every meeting has in the list.
- **Yours to change.** Click a sentence to edit it, tick off what is done, give a voice its name once and it is right everywhere. Nothing you changed is overwritten without asking.
- **Questions**, about one meeting or about all of them. "What exactly did Arjun promise?", "What did we decide about the price, and when?", "Write a follow-up e-mail." The answers say where they come from as well.
- **Found again.** <kbd>⌘</kbd><kbd>K</kbd> (<kbd>Ctrl</kbd>+<kbd>K</kbd>) goes through the summaries, transcripts and notes of all meetings, and answers questions about them.

Copy a summary, save it as Markdown, or let OpenDictate keep a folder of Markdown files up to date, for Obsidian and the like. The summary suits the meeting: OpenDictate recognises a stand-up, a one-on-one, a client call, an interview or a talk, and says so below the title, where you can change it. You can add types of your own. Meetings in any language work, and the summary can be in another one.

If the connection drops, the recording goes on and the rest is caught up on later. If the computer crashes, the recording is still there when OpenDictate starts again.

> [!IMPORTANT]
> Tell the others that you are recording. In many places you need their consent.

## Dictation

There is one key: <kbd>Right ⌘</kbd> on a Mac, <kbd>Right Ctrl</kbd> on Linux. (On Windows there are two shortcuts, <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Space</kbd> and the same with <kbd>Shift</kbd>.) You can choose others.

| | |
| --- | --- |
| **Tap** it | and speak. Tap again, and your words are typed where the cursor is. |
| **Hold** it | and say what should happen to the text you have selected. If nothing is selected, something new is written. |
| **Tap it twice** | instead of holding, for keys that can't be held, like the Copilot key. |
| <kbd>Esc</kbd> | cancels. |

| With text selected | With nothing selected |
| --- | --- |
| "Make this sound friendlier" | "Write a short thank-you note to the team" |
| "Translate it into German" | "A polite reply that I'll be ten minutes late" |
| "Correct the grammar but keep my tone" | "A regex that matches an e-mail address" |

<picture>
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="docs/strip-dark.png" />
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/strip.png" />
  <source media="(prefers-color-scheme: dark)" srcset="docs/strip-dark.webp" />
  <img src="docs/strip.webp" alt="The strip at the edge of the screen while you dictate: it shows your voice, turns it into your words, takes out what is too much, puts the rest right, and types it" />
</picture>

A small strip at the edge of the screen shows that it listens. When you are done, your voice turns into your words, they are put right, and they are typed where your cursor is. On a Mac you see them fly there, in apps that say where that is, such as Notes, Safari and Terminal.

- **Every app**, because the text is simply pasted. Terminals get their own shortcut, and what was on your clipboard comes back afterwards.
- **Cleaned up, if you like.** Punctuation, "um"s and false starts, and spoken instructions such as "new paragraph", "as a list" or "scratch that".
- **A second or so** from the end of your sentence to the text. You can already speak the next one while the last is being written.
- **Nothing is lost.** If a transcription fails, the recording is kept and can be tried again.
- **Quick actions** for the selected text, such as correcting the spelling, from the menu bar or the command line.
- **Names and terms** you use a lot are spelled the way you wrote them down.

## Models, and what they cost

Two kinds of work are done by models: turning **speech into text**, and working with the **text** (cleaning up, commands, summaries).

**Speech can stay on your computer.** Choose a model under *Settings, Speech and AI, On this Mac* (or *On this computer*): it is downloaded once, tried out, and from then on dictations and meetings are written down without an account, a key or the internet. [More about these models](#speech-models-on-your-computer). That can be all: without a model for the text, what you say is typed as you said it, and meetings aren't summed up.

**The text part can run on your ChatGPT plan.** With Plus or Pro, choose *Continue with ChatGPT*: OpenDictate then uses the plan instead of an API key, through the way OpenAI provides for open-source apps. You can see and limit its share in ChatGPT's settings. Turning speech into text isn't part of the plan.

| | Speech | Text | |
| --- | :---: | :---: | --- |
| **This computer** | ● | | nothing to pay, no key |
| **ChatGPT** Plus or Pro | | ● | sign in, no key |
| **OpenRouter** | ● | ● | one key for nearly all models: [get one](https://openrouter.ai/keys) |
| **OpenAI** | ● | ● | [key](https://platform.openai.com/api-keys) |
| **Mistral** | ● | ● | [key](https://console.mistral.ai/api-keys) |
| **Groq** | ● | ● | [key](https://console.groq.com/keys) |
| **Google Gemini** | | ● | [key](https://aistudio.google.com/apikey) |
| **Anthropic** | | ● | [key](https://console.anthropic.com/settings/keys) |
| **Your own server** | ● | ● | anything that speaks the OpenAI API |

Models we suggest, with prices at OpenRouter in December 2026:

| For | Model | |
| --- | --- | --- |
| Dictation | `openai/gpt-transcribe` | about $0.30 per hour of speech, 1.0 s for a sentence or two |
| | `microsoft/mai-transcribe-2.5` | $0.10 per hour, 1.1 s |
| | `mistralai/voxtral-mini-transcribe-3-1` | $0.20 per hour, 0.9 s |
| | `openai/whisper-large-v3-turbo` | $0.02 per hour, 1.4 s |
| Meetings | `microsoft/mai-transcribe-2.5` | $0.10 per hour, tells voices apart |
| Cleaning up, commands | ChatGPT plan, or `anthropic/claude-haiku-5.5` | part of the plan, or a fraction of a cent each |
| Summaries | ChatGPT plan, or `anthropic/claude-sonnet-5.6` | part of the plan, or some 15 cents for an hour-long meeting |

The times are medians of twelve short dictations over a home connection, in English and Turkish.

Telling voices apart takes a model that can do it. There are several at OpenRouter and at Mistral, and one that runs on your computer. OpenAI has one as well, but [shuts it down](https://developers.openai.com/api/docs/deprecations) on 26 February 2027.

### Speech models on your computer

| Model | Download | Languages | Good for |
| --- | ---: | :---: | --- |
| Whisper Large v3 Turbo | 620 MB | 99 | the best choice where the graphics chip is strong, as in Macs with Apple silicon |
| Cohere Transcribe 2 Nano | 386 MB | 14 | accurate, and quick without a graphics chip, too |
| Parakeet Ultra | 550 MB | 25 | European languages, quick without a graphics chip, too |
| Whisper Small | 270 MB | 99 | little room and a slow computer; it got twice as many words wrong as the large ones in our test, in Turkish |
| Whisper Large v3 | 1.2 GB | 99 | difficult recordings, when there is time |

Nine seconds of speech take 0.05 to 0.35 seconds on an M5 Max. On its processor alone, the two large Whisper models take six to seven seconds and the other three about one, and most processors are slower than that. OpenDictate looks at what your computer has and recommends one.

For meetings a second, small model comes along (Nemotron 3 Diarization, 109 MB). It tells the voices apart.

The models use the graphics chip through Metal on Macs with Apple silicon, and through Vulkan on Windows and Linux; its driver usually brings that along. Without one, the processor does the work. After twenty minutes without speech they are taken out of memory again. Who made them, and under which licences: [THIRD-PARTY.md](THIRD-PARTY.md).

<details>
<summary><b>The text on your own computer, too</b></summary>

Under *Settings, Speech and AI*, choose *Add address* beside *Your own server*, and enter the address of anything that implements the OpenAI API:

- for text, anything with `POST /v1/chat/completions`, such as Ollama (`http://localhost:11434/v1`), LM Studio (`http://localhost:1234/v1`), llama.cpp or vLLM;
- for speech, if you would rather use a server than what OpenDictate brings along, anything with `POST /v1/audio/transcriptions`, such as [speaches](https://github.com/speaches-ai/speaches) (faster-whisper), LocalAI or a whisper.cpp server.

Long meetings are read in smaller parts then, so that they fit into the memory of such models. For questions about all of your meetings they need more of it than Ollama gives them by default: start it with `OLLAMA_CONTEXT_LENGTH=16000`. Whisper on a server doesn't tell voices apart: in a call you still see what you said and what the others said.
</details>

## Installing

Take the latest version from the [releases page](https://github.com/burakgon/opendictate-desktop/releases/latest).

| | |
| --- | --- |
| **macOS** 12.3 or later | `.dmg`, for Apple silicon and for Intel. Signed and notarized. Recording calls needs macOS 14.4. |
| **Linux** | [`OpenDictate-x86_64.AppImage`](https://github.com/burakgon/opendictate-desktop/releases/latest/download/OpenDictate-x86_64.AppImage), one file for every distribution |
| **Windows** 10 or later | `-setup.exe` or `.msi`. Experimental, see below. |

At the first start it takes a minute to choose where speech becomes text, on your computer or online, and to try it. After that OpenDictate lives in the menu bar or the system tray. It keeps itself up to date: new versions come in the background, and are installed while you aren't using it. What is new stands under *Settings, About*.

### macOS

- **Microphone:** macOS asks the first time you dictate or record.
- **System audio:** macOS asks the first time you record a call. OpenDictate listens to the computer's sound only while it records one.
- **Accessibility** (System Settings, Privacy & Security): lets it paste into other apps, read the text you select, and watch single keys such as Right ⌘. Without it, texts are put on the clipboard.
- **fn as the shortcut:** set *System Settings, Keyboard, Press 🌐 key to* to *Do Nothing*.
- **Reminder:** if you like, OpenDictate asks whether to record when a call begins. It looks at which app uses the microphone, not at what is said.

### Windows

The Windows version is built and tested automatically, but few people have used it on a real computer so far. Please [tell us](https://github.com/burakgon/opendictate-desktop/issues) what works and what doesn't. SmartScreen warns about the installer because it isn't signed (*More info*, *Run anyway*). Text can't be pasted into apps that run as administrator.

A call is recorded from the speakers or headphones that are the default in the sound settings of Windows. If your call app uses other ones, the others are missing from the recording.

### Linux

Allow the file to be run (*Properties, Permissions* in your file manager) and open it. It puts itself into `~/.local/bin` and into the menu of applications, so you can delete the download. Or do all of that in a terminal:

```sh
curl -fL -o /tmp/OpenDictate https://github.com/burakgon/opendictate-desktop/releases/latest/download/OpenDictate-x86_64.AppImage
chmod +x /tmp/OpenDictate && /tmp/OpenDictate
```

To remove it, delete `~/.local/bin/opendictate` and `~/.local/share/applications/io.github.burakgon.OpenDictate.desktop`. An AppImage that you keep in a folder of your own choice stays there.

Until 0.5.3 there were packages as well. If you have one, open the AppImage once: it takes over with everything as it was. Then uninstall the package, which is called `open-dictate`, or `opendictate-desktop-bin` on Arch. (Should you ever go back to a package and miss it in the menu, delete `~/.local/share/applications/OpenDictate.desktop`, which hides it there.)

It works on Wayland (KDE Plasma, GNOME, Hyprland, Sway and others) and X11. To type into other apps and to see a single key such as Right Ctrl, OpenDictate needs access to `/dev/uinput` and `/dev/input`. It offers to set that up: a small udev rule gives the person sitting at the computer access, at once and without logging out.

If you would rather not, choose *How keys are heard: Through the desktop* under *Settings, Dictation, More* (key combinations only, on KDE Plasma, GNOME 48 and Hyprland), or bind `opendictate toggle` in your desktop's own settings.

Calls are recorded with PipeWire or PulseAudio, from what goes to the default output.

<details>
<summary><b>Setting up the access by hand</b></summary>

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

</details>

<details>
<summary><b>If the window stays empty, or something else looks wrong</b></summary>

OpenDictate uses the GTK and WebKit of your system where they are current, and the ones it brings along otherwise. Start it with `OPENDICTATE_LIBRARIES=own` or `OPENDICTATE_LIBRARIES=system` to see whether the others do better, and please [tell us](https://github.com/burakgon/opendictate-desktop/issues).
</details>

## From the command line

Commands go to the running app, which is started if need be. On a Mac every command is also a URL, for Shortcuts, Raycast and the like: `open opendictate://toggle`, `open opendictate://meeting`.

```text
opendictate toggle            start dictating, or stop
opendictate command           start a spoken command, or stop
opendictate stop | cancel     stop and write it down, or throw it away
opendictate retry             try the last failed transcription again
opendictate action <id>       run a quick action on the selected text
opendictate meeting [what]    record a meeting, or end it
opendictate show [page]       open the window
opendictate update            install the newest version now, and restart
opendictate --hidden          start in the background
```

Quick actions: `fix`, `formal`, `shorter`, `english`, `bullets`, `explain`, and your own. Meetings: `start`, `stop`, `pause`, `resume`, `mute`, `unmute`, and `room` to record nothing but the microphone. Pages: `meetings`, `dictations`, `settings`, and of the settings `general`, `models`, `dictation`, `commands`, `meeting-settings`, `microphone`, `about`.

## Privacy

- Sound and text go to the providers you chose, and to nobody else. There is no telemetry.
- With a speech model on your computer, the sound doesn't leave it at all.
- Meetings, dictations, settings and keys are files on your computer that only you can read. The sound of a meeting is deleted after 30 days, or whenever you say.
- What passes through the clipboard is marked so that clipboard managers don't keep it.
- Once a day OpenDictate looks on GitHub whether there is a new version, and installs it if it carries the right signature. You can turn that off.

## Questions

<details>
<summary><b>I hear the sounds, but no text appears</b></summary>

OpenDictate pastes with <kbd>Ctrl</kbd>+<kbd>V</kbd>, or <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>V</kbd> where it sees a terminal (on KDE Plasma, Hyprland, Sway and X11; GNOME on Wayland doesn't tell which window is in front). If an app needs something else, choose a fixed shortcut under *Settings, Dictation, More*: <kbd>Shift</kbd>+<kbd>Insert</kbd> works nearly everywhere on Linux. If pasting isn't possible at all, the text is on your clipboard.
</details>

<details>
<summary><b>How does it read what I selected?</b></summary>

Where an app offers it, through the accessibility interface of macOS. Otherwise it presses the shortcut for copying, reads the result and puts your clipboard back. On Linux it can use the primary selection instead.
</details>

<details>
<summary><b>Whisper writes "Thank you." although I said nothing</b></summary>

Whisper does that with silence. OpenDictate skips silent recordings and filters the most common of these phrases. Other models don't do it.
</details>

<details>
<summary><b>The strip is hidden behind other windows on Linux</b></summary>

Install `gtk-layer-shell`. GNOME on Wayland doesn't support it, and there is no strip there: sounds and notifications say the same. You can also turn it off.
</details>

## Building it

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 20 or later, [CMake](https://cmake.org), a C++ compiler, and what [Tauri needs](https://v2.tauri.app/start/prerequisites/) on your system; on Linux also the ALSA headers (`libasound2-dev` or `alsa-lib`), and on Linux and Windows the [Vulkan SDK](https://vulkan.lunarg.com) and the SPIR-V headers.

```sh
git clone https://github.com/burakgon/opendictate-desktop.git
cd opendictate-desktop
npm install
cargo build --manifest-path src-tauri/Cargo.toml --bin opendictate-engine   # once: it runs speech models
npm run tauri dev       # the app, while you work on it
npm run tauri build     # installers in src-tauri/target/release/bundle
```

[CONTRIBUTING.md](CONTRIBUTING.md) says how to test it, how the code is laid out and how a release is made. Help is welcome, most of all from people on Windows, GNOME and Hyprland.

## Thanks

To [Dictate](https://github.com/DevEmperor/DictateKeyboard) by DevEmperor, the Android keyboard that this began with, to the makers of the [speech models](THIRD-PARTY.md) and of [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp), which runs them, and to the people behind [Tauri](https://tauri.app), [React](https://react.dev), [cpal](https://github.com/RustAudio/cpal), [Symphonia](https://github.com/pdeljanov/Symphonia), [evdev](https://github.com/emberian/evdev), [ashpd](https://github.com/bilelmoussaoui/ashpd) and [arboard](https://github.com/1Password/arboard).

[MIT](LICENSE) © Burak Gon
