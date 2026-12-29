<h1 align="center">
  <a href="https://bgnresearch.com/opendictate/#film"><picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/pictures/opendictate.png" />
    <img src="docs/pictures/opendictate.webp" width="100%" alt="OpenDictate: type by talking, in any app. A laptop opens in the dark, one key lights up, somebody speaks, and the finished sentence stands in a mail." />
  </picture></a>
</h1>

<p align="center">
  <a href="https://github.com/burakgon/opendictate-desktop/releases/latest/download/OpenDictate-Mac-Apple-Silicon.dmg"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/mac-dark.png" /><img src="docs/pictures/mac.png" width="214" alt="Download for Mac" /></picture></a>
  <a href="https://github.com/burakgon/opendictate-desktop/releases/latest/download/OpenDictate-Windows.exe"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/windows-dark.png" /><img src="docs/pictures/windows.png" width="214" alt="Download for Windows" /></picture></a>
  <a href="https://github.com/burakgon/opendictate-desktop/releases/latest/download/OpenDictate-x86_64.AppImage"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/linux-dark.png" /><img src="docs/pictures/linux.png" width="214" alt="Download for Linux" /></picture></a>
</p>

<p align="center">
  <a href="https://bgnresearch.com/opendictate/#film"><b>Watch the film</b></a> &nbsp;·&nbsp; <a href="https://bgnresearch.com/opendictate/"><b>Walk through it</b></a><br />
  <sub>Free and open source. A Mac with Intel needs <a href="https://github.com/burakgon/opendictate-desktop/releases/latest/download/OpenDictate-Mac-Intel.dmg">another file</a>. <a href="CHANGELOG.md">What is new</a></sub>
</p>

Tap a key and speak. What you meant to say stands where your cursor is. And when you meet, you get back what was decided, who does what, and by when.

OpenDictate is a small app for macOS, Windows and Linux. There is no account to make, and no server of ours behind it. What you say is written down on your own computer, without the internet, or by the online service you like best. For everything else it uses the ChatGPT plan you may already pay for, an API key of yours, or a model on your own computer.

## Dictation

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/pictures/dictation.png" />
    <img src="docs/pictures/dictation.webp" width="100%" alt="The strip of OpenDictate at the bottom of a laptop’s screen. Somebody says: um, so, let’s meet on Thursday, no, wait, Friday at ten. The key is tapped, the hesitation burns away, and “Let’s meet on Friday at ten.” flies into the open mail." />
  </picture>
</p>

**Say it the way it comes.** Tap <kbd>Right ⌘</kbd>, speak, and tap it again. A second or so later your words are where your cursor is.

- **In every app.** Mail, chat, editor or terminal: the text is simply pasted, and what was on your clipboard comes back afterwards.
- **Tidied up, if you like.** Punctuation is added, "um"s and false starts are left out, and "new paragraph", "as a list" or "scratch that" is done instead of written.
- **You see it coming.** The words appear in the strip while you speak, if you have a speech model on your computer.
- **Right for where you type.** Proper in an e-mail, relaxed in a chat, and as you like it in any other app.
- **Without the music.** A video goes on in the background? It plays on, and is left out of your text. If you would rather have silence, your computer is muted while you speak.
- **With your words.** Names and terms you use a lot are spelled the way you wrote them down. Correct a name once, and it is remembered.
- **Never lost.** If writing it down fails, the recording is kept and can be tried again. You can also go back to an older dictation, hear it, and have it written by another model.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/pictures/home-dark.png" />
    <img src="docs/pictures/home.png" width="860" alt="The window of OpenDictate: what a tap of the key does, what holding it does, a button to record a meeting, and below them everything that was dictated and recorded today." />
  </picture>
</p>

## Commands

**Hold it to change what’s there.** Hold the key instead of tapping it, and say what should happen to the text you have selected. If nothing is selected, something new is written.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/pictures/command.png" />
    <img src="docs/pictures/command.webp" width="100%" alt="The key glows blue while it is held. A list is selected in a mail, somebody says: make this one friendly sentence, and ask her to find the venue. The sentence takes the place of the list." />
  </picture>
</p>

| With text selected | With nothing selected |
| --- | --- |
| "Make this sound friendlier" | "Write a short thank-you note to the team" |
| "Translate it into German" | "A polite reply that I'll be ten minutes late" |
| "Correct the grammar but keep my tone" | "A regex that matches an e-mail address" |

These are the keys. You can choose others.

| | Mac | Windows | Linux |
| --- | --- | --- | --- |
| **Dictate** | tap <kbd>Right ⌘</kbd> | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Space</kbd> | tap <kbd>Right Ctrl</kbd> |
| **Command** | hold <kbd>Right ⌘</kbd> | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>Space</kbd> | hold <kbd>Right Ctrl</kbd> |
| **Cancel** | <kbd>Esc</kbd> | <kbd>Esc</kbd> | <kbd>Esc</kbd> |

## Meetings

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/pictures/voices.png" />
    <img src="docs/pictures/voices.webp" width="100%" alt="A laptop records on a round table at night. Five people speak, and over whoever speaks a lamp of their own colour lights up. Then the page they get: what was decided, and who does what by when." />
  </picture>
</p>

**Five people talk. You get one page.** Press **Record meeting**. There is nothing to choose: OpenDictate finds out by itself whether it is a call or people around a table. When you stop, you get what came out of it in a few sentences, what was decided, and who does what by when.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/pictures/meeting-dark.png" />
    <img src="docs/pictures/meeting.png" width="860" alt="A meeting in OpenDictate: what came out of it, and what is to do, by whom and by when. Every voice has a colour, and every point leads to the moment it was said." />
  </picture>
</p>

- **No bot joins the call.** Zoom, Meet, Teams or a browser tab: your microphone is recorded, and whatever your computer plays. Around a table, one microphone is enough.
- **Every point leads to where it was said.** Click the time next to it to read the passage, and to hear it.
- **Every voice has a colour.** Give it its name once, and it is right everywhere.
- **Ask your meetings.** On the page *Meetings*: "What did we decide about the price, and when?" The answer comes from all of them, and says where it was said.
- **Yours to change.** Click a sentence to edit it, correct what was misheard, and tick off what is done. Nothing you changed is overwritten without asking.

<details>
<summary><b>More about meetings</b></summary>

- **While it records,** what is said is written down, and you can take notes next to it. They find their way into the summary, and it says which points come from them.
- **The summary is written in two passes.** The second one compares the first with the transcript and corrects what is wrong, missing, or more certain than it was in the meeting. A point for which the model can't name a passage says so.
- **It suits the meeting.** OpenDictate recognises a stand-up, a one-on-one, a client call, an interview or a talk, and says so below the title, where you can change it. You can add types of your own.
- **Voices** are told apart and stay the same person from the first minute to the last. If colleagues sit next to you during a call, say so in the menu of the meeting, and they are told apart too. If the others also come out of your loudspeakers and back into the microphone, that echo is recognised and left out.
- **Recordings you already have,** sound or video, can be dropped anywhere on the window, as many as you like.
- **Any language.** The summary can be in another one than the meeting, and the transcript can be translated, line by line.
- **Share it.** Copy a summary, save it as PDF, Word, text, Markdown or subtitles, save the sound, or let OpenDictate keep a folder of Markdown files up to date, for Obsidian and the like.
- **Deleted by mistake?** Deleted meetings can be brought back for 30 days.
- **If something goes wrong:** when the connection drops, the recording goes on and the rest is caught up on later. When the computer crashes, the recording is still there the next time OpenDictate starts.

</details>

> [!IMPORTANT]
> Tell the others that you are recording. In many places you need their consent.

## On your computer, or online

You choose where speech becomes text. **On your computer** it is free, private, and works without the internet. **Online** it is quick on any computer, and there is nothing to download. Tidying up, commands and summaries run on your ChatGPT plan, with a key of yours, or on a server of your own.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/pictures/models-dark.png" />
    <img src="docs/pictures/models.png" width="860" alt="The way of a dictation, opened at the top of the window: which microphone hears you, which model writes it down, which one tidies it up, and where it is typed and kept." />
  </picture>
</p>

| | Speech | Text | What it takes |
| --- | :---: | :---: | --- |
| **This computer** | ● | | nothing: no key, and nothing to pay |
| **ChatGPT** Plus or Pro | | ● | signing in, no key |
| **OpenRouter** | ● | ● | one key for nearly all models ([get one](https://openrouter.ai/keys)) |
| **OpenAI** | ● | ● | a key ([get one](https://platform.openai.com/api-keys)) |
| **Mistral** | ● | ● | a key ([get one](https://console.mistral.ai/api-keys)) |
| **Groq** | ● | ● | a key ([get one](https://console.groq.com/keys)) |
| **Google Gemini** | | ● | a key ([get one](https://aistudio.google.com/apikey)) |
| **Anthropic** | | ● | a key ([get one](https://console.anthropic.com/settings/keys)) |
| **Your own server** | ● | ● | its address (Ollama, LM Studio and the like) |

[Which models we suggest, and what they cost](docs/models.md)

## Privacy

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/pictures/local.png" />
    <img src="docs/pictures/local.webp" width="100%" alt="The laptop is closed, and only a thin line of light is left. It can all stay on your computer." />
  </picture>
</p>

- Sound and text go to the services you chose, and to nobody else. There is no telemetry.
- With a speech model on your computer, the sound doesn't leave it at all.
- Meetings, dictations, settings and keys are files on your computer that only you can read. The sound of a meeting is deleted after 30 days, that of a dictation after 7, or whenever you say.
- What passes through the clipboard is marked so that clipboard managers don't keep it.
- Once a day OpenDictate looks on GitHub whether there is a new version, and installs it if it carries the right signature. You can turn that off.

## Installing

<table>
  <tr>
    <th align="left">Mac</th>
    <td><a href="https://github.com/burakgon/opendictate-desktop/releases/latest/download/OpenDictate-Mac-Apple-Silicon.dmg">Apple silicon</a> or <a href="https://github.com/burakgon/opendictate-desktop/releases/latest/download/OpenDictate-Mac-Intel.dmg">Intel</a>, with macOS 12.3 or later. Signed and notarized. Recording calls, and keeping music out of a dictation, needs macOS 14.4.</td>
  </tr>
  <tr>
    <th align="left">Windows</th>
    <td><a href="https://github.com/burakgon/opendictate-desktop/releases/latest/download/OpenDictate-Windows.exe">Installer</a> for Windows 10 or later. Experimental, see below.</td>
  </tr>
  <tr>
    <th align="left">Linux</th>
    <td><a href="https://github.com/burakgon/opendictate-desktop/releases/latest/download/OpenDictate-x86_64.AppImage">One file</a> for every distribution, on Wayland and X11.</td>
  </tr>
</table>

At the first start it takes a minute to choose where speech becomes text, and to try it. After that OpenDictate lives in the menu bar or next to the clock. It keeps itself up to date: new versions come in the background, and are installed while you aren't using it.

<details>
<summary><b>On a Mac</b>: what it asks you for</summary>

- **Microphone:** macOS asks the first time you dictate or record.
- **System audio:** macOS asks the first time you record a call, or when you want music and videos to stay out of your dictations. OpenDictate listens to the computer's sound only while you record or dictate.
- **Accessibility** (System Settings, Privacy & Security): lets it paste into other apps, read the text you select, and watch single keys such as Right ⌘. Without it, texts are put on the clipboard.
- **fn as the shortcut:** set *System Settings, Keyboard, Press 🌐 key to* to *Do Nothing*.
- **Reminder:** if you like, OpenDictate asks whether to record when a call begins. It looks at which app uses the microphone, not at what is said.

</details>

<details>
<summary><b>On Windows</b>: what to expect</summary>

The Windows version is built and tested automatically, but few people have used it on a real computer so far. Please [tell us](https://github.com/burakgon/opendictate-desktop/issues) what works and what doesn't. SmartScreen warns about the installer because it isn't signed (*More info*, *Run anyway*). Text can't be pasted into apps that run as administrator.

A call is recorded from the speakers or headphones that are the default in the sound settings of Windows. If your call app uses other ones, the others are missing from the recording. There is also an [MSI package](https://github.com/burakgon/opendictate-desktop/releases/latest/download/OpenDictate-Windows.msi).

</details>

<details>
<summary><b>On Linux</b>: how to start it</summary>

Allow the file to be run (*Properties, Permissions* in your file manager) and open it. It puts itself into `~/.local/bin` and into the menu of applications, so you can delete the download. Or do all of that in a terminal:

```sh
curl -fL -o /tmp/OpenDictate https://github.com/burakgon/opendictate-desktop/releases/latest/download/OpenDictate-x86_64.AppImage
chmod +x /tmp/OpenDictate && /tmp/OpenDictate
```

If you have one of the packages there were until 0.5.3, open the file once, and then uninstall the package. [More about Linux](docs/linux.md)

</details>

## More

- [Models, and what they cost](docs/models.md)
- [OpenDictate on Linux](docs/linux.md)
- [From the command line, Shortcuts and Raycast](docs/command-line.md)
- [Questions](docs/questions.md)
- [Building it, and helping](CONTRIBUTING.md). Help is welcome, most of all from people on Windows, GNOME and Hyprland.

## Thanks

To [Dictate](https://github.com/DevEmperor/DictateKeyboard) by DevEmperor, the Android keyboard that this began with, to the makers of the [speech models](THIRD-PARTY.md) and of [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp), which runs them, and to the people behind [Tauri](https://tauri.app), [React](https://react.dev), [cpal](https://github.com/RustAudio/cpal), [Symphonia](https://github.com/pdeljanov/Symphonia), [evdev](https://github.com/emberian/evdev), [ashpd](https://github.com/bilelmoussaoui/ashpd) and [arboard](https://github.com/1Password/arboard).

<br />

<p align="center">
  <a href="https://bgnresearch.com/"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/made-dark.png" /><img src="docs/pictures/made.png" width="200" alt="Made by BGN Research" /></picture></a><br />
  <sub><a href="LICENSE">MIT</a> © BGN Research</sub>
</p>
