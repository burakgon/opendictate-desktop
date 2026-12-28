# Contributing to OpenDictate

Thanks for helping! Bug reports, ideas and pull requests are all welcome.

## Development setup

1. Install [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 20+, [CMake](https://cmake.org), a C++ compiler and the
   [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).
   On Linux you also need the ALSA development headers (`libasound2-dev` on Debian/Ubuntu, `alsa-lib` on Arch), and on
   Linux and Windows the Vulkan SDK with the SPIR-V headers: `.github/actions/engine` shows how CI gets them.
2. `npm install`
3. `cargo build --manifest-path src-tauri/Cargo.toml --bin opendictate-engine` builds the program that runs speech models.
   Once is enough: the next step doesn't do it, and without it OpenDictate says that it can't run them.
4. `npm run tauri dev` starts the app with hot reload for the UI.

Useful commands:

```sh
npm run typecheck                                   # TypeScript
cargo test --manifest-path src-tauri/Cargo.toml     # Rust unit tests
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings   # lints, as CI runs them
```

### The window without the app

`npm run dev` and a browser at <http://localhost:1420> are enough to work on the window: it then talks to a stand-in
for the backend with made-up meetings (`src/dev/mock.ts`), which is left out of real builds. The part after `#` is the
page, and a few options show what is hard to get to otherwise:

| Address | Shows |
| --- | --- |
| `/#meeting/demo`, `/#models`, `/#meeting-settings` | a page directly |
| `/?scene=empty`, `/?scene=welcome`, `/?scene=trouble` | no meetings yet, the first start, everything that can go wrong |
| `/?record`, `/?record=room&from=1200` | a recording that is running |
| `/?local`, `/?update` | a speech model on this computer, a new version |
| `/?os=linux`, `/?os=windows` | the window as on Linux and on Windows |
| `/overlay.html`, `/overlay.html?take=typed&at=4.2` | the strip at the edge of the screen in all its states, as on Linux and Windows; one of them, and one moment of it |

The strip on macOS is a native one, drawn with Metal. `OD_STRIPS=/some/folder cargo run --manifest-path src-tauri/Cargo.toml`
puts pictures of all its states there. `OD_FILM=typed` puts one of them there, picture by picture, `OD_GROUND=230` is another
grey behind it, and `OD_TOP=1` has it at the upper edge. Both strips follow the same story: whoever changes one of them
(`src/strip`, `src-tauri/src/macos/overlay`) changes the other as well.

### Meetings without a meeting

`OPENDICTATE_TEST_AUDIO` and `OPENDICTATE_TEST_SYSTEM_AUDIO` (below) stand in for the microphone and for the computer's
sound, so a call can be played through the whole app. `src-tauri/src/meetings/rehearsal.rs` does the same without the app:
it takes WAV files and prints the transcript and the summary that real models make of them. Use it when you change
something about cutting, matching voices or the prompts. `OD_MODELS=/folder/with/models OD_STT=local:whisper-large-v3-turbo`
has the speech model run on your computer.

### Speech models

`opendictate-engine` runs them, a program of its own: whatever happens to it, a recording goes on. OpenDictate starts it when
there is something to write down, talks to it through its standard input and output (`src-tauri/src/local/protocol.rs`), and
starts it anew when it is gone. What models there are says `src-tauri/src/local/catalogue.rs`, with the version and the
checksum of each file; a new one needs a reason to be there, and an entry in [THIRD-PARTY.md](THIRD-PARTY.md).

```sh
# real speech through the real engine, as CI does it with the finished packages
OD_ENGINE=$PWD/src-tauri/target/debug/opendictate-engine OD_MODEL=/path/whisper-tiny.gguf OD_WAV=/path/jfk.wav \
  cargo test --manifest-path src-tauri/Cargo.toml --lib hears_real_speech -- --ignored --nocapture
```

Set `RUST_LOG=opendictate_lib=debug` to see what the engine is doing (hotkey events, timings, …).

On macOS, `npm run tauri build -- --bundles app` builds `OpenDictate.app`. Running its binary from a terminal
(`src-tauri/target/release/bundle/macos/OpenDictate.app/Contents/MacOS/opendictate`) is handy for development: it
inherits the terminal's Accessibility and microphone permissions, whereas the app opened from Finder has its own.

### Handy environment variables

| Variable | Effect |
| --- | --- |
| `RUST_LOG=opendictate_lib=debug` | Verbose logs |
| `OPENDICTATE_TEST_AUDIO=/path/to.wav` | Use this WAV instead of the microphone (it is never opened) - for testing the pipeline |
| `OPENDICTATE_TEST_SYSTEM_AUDIO=/path/to.wav` | The same for what the computer plays during a call |
| `OPENDICTATE_TEST_OUTPUT=/path/to.txt` | What would be typed into another app goes into this file |
| `OPENDICTATE_NO_LAYER_SHELL=1` | Show the overlay as a regular window instead of a Wayland layer surface |

### Where things are

```text
src/                   the window (React, TypeScript): pages/, components/, lib/
  styles/              what it looks like: colours, base, window, settings, start, overlay, and what
                       is different on Windows and Linux (systems)
  strip/               the strip at the edge of the screen on Linux and Windows (without React):
                       what happens when, how the light moves, and how it is drawn
  dev/                 the stand-in for the backend
src-tauri/src/
  engine.rs            dictation: shortcut, record, transcribe, clean up or carry out, insert
  providers.rs         speech-to-text and chat clients for OpenAI-compatible APIs
  chatgpt.rs           signing in with ChatGPT and using its plan
  llm.rs               one way to ask any language model
  local/               speech models on this computer: the list, downloading, talking to the engine, voices
  bin/opendictate-engine.rs   the program that runs them
  audio.rs             the microphone, resampling, silence, WAV
  output.rs            the clipboard, reading the selection, pressing keys
  active_app.rs        which app has the focus
  apps.rs              what an app is called, its icon, and whether it is for e-mail or for chatting
  corrections.rs       whether a word was put right after it was typed (macos/corrections.rs looks)
  ear.rs, words.rs     what the strip shows: how loud it is, and which word became which
  hotkeys/             evdev, XDG portal, native shortcuts, macOS event tap
  macos/               strip, window, pasteboard, keys, permissions, the computer's sound
  meetings/
    mod.rs             the life of a meeting, from recording to summary
    capture.rs         microphone and computer sound, side by side and in step
    echo.rs            takes the others out of the microphone
    speech.rs          finds pauses, to cut the sound where nobody speaks
    transcribe.rs      pieces to text, and the same voice to the same person
    stt.rs             what each speech model can do
    summary.rs         draft, check, long meetings in parts, answers to questions
    store.rs           the files, and searching them
    across.rs          questions about all meetings at once
    export/            meetings as files: Markdown, rich text, PDF, Word, subtitles, sound
assets/icons/          the drawings behind src-tauri/icons, small sizes drawn for themselves (Assets.car is made of OpenDictate.icon with actool)
```

## Releasing

1. Add a `## [x.y.z] - YYYY-MM-DD` section to `CHANGELOG.md` and commit it. It is what the release page and OpenDictate
   itself show as new.
2. `npm run release -- x.y.z` sets the version in every manifest, runs the checks, commits, tags `vx.y.z` and pushes.
3. GitHub Actions builds Linux, macOS (Apple Silicon and Intel) and Windows, uploads the installers together with signed
   update files and `latest.json`, and publishes the release when every build has succeeded. Running copies of OpenDictate
   then update themselves.

The installers are called the same in every release (`scripts/name-files.sh`), because the buttons in the readme lead to
`releases/latest/download/<name>`.

Updates are signed with the key in the `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` secrets; the
matching public key is in `tauri.conf.json`. **Keep a backup of that private key**: without it, installed copies can no
longer be updated automatically.

## Signed macOS builds

`npm run release:mac` (`scripts/macos-release.sh`) builds a universal OpenDictate.app (Apple Silicon + Intel) and a DMG
into `src-tauri/target/release/macos-release/`, signs them with the **Developer ID Application** identity in your keychain
that stays valid longest (or `APPLE_SIGNING_IDENTITY`), and notarizes and staples both when it finds credentials. Without a Developer ID it
falls back to ad-hoc signing. It refuses certificates that Apple has revoked: macOS blocks apps signed with them.

1. **Certificate.** developer.apple.com → *Certificates* → **+** → *Developer ID Application* → **G2 Sub-CA**, with a
   certificate signing request from Keychain Access (*Certificate Assistant → Request a Certificate From a Certificate
   Authority*), or let `scripts/macos-renew-certificate.sh` make the request and pick up the result. Xcode's *Manage Certificates* works too, but may issue it from Apple's previous
   intermediate, which expires on 1 February 2027. Only the Account Holder, or an Admin they allowed, can create one.
2. **Notarization credentials**, one of:
   - an app-specific password stored once: `xcrun notarytool store-credentials opendictate --apple-id <apple id> --team-id <team id>`,
     then `NOTARY_PROFILE=opendictate npm run release:mac`;
   - an App Store Connect API key (*Users and Access → Integrations*): `APPLE_API_KEY=<key id> APPLE_API_ISSUER=<issuer id>
     APPLE_API_KEY_PATH=/path/AuthKey_<key id>.p8 npm run release:mac`.

The result is checked with Gatekeeper (`spctl`) at the end. A Developer ID signature also means macOS keeps the
Accessibility and microphone permissions across updates.

**Releases on GitHub** are signed and notarized the same way when these repository secrets exist (otherwise they are
ad-hoc signed). `scripts/macos-signing-secrets.sh DeveloperID.p12` sets them: export the identity from Keychain Access
(*My Certificates* → right-click → *Export…*), run the script, and it checks the certificate with Apple, asks for an
Apple ID and app-specific password for notarization (or takes `APPLE_API_KEY`, `APPLE_API_ISSUER`, `APPLE_API_KEY_PATH`)
and verifies them before storing anything (`--check` stops there; `--certificate-only` replaces just the certificate, e.g. a
renewed one, and keeps the notarization secrets). It also saves them as the notarytool profile `opendictate`,
so `NOTARY_PROFILE=opendictate npm run release:mac` notarizes local builds too.

| Secret | Value |
| --- | --- |
| `APPLE_CERTIFICATE` | the Developer ID identity exported from Keychain Access as `.p12`, base64-encoded (`base64 -i cert.p12`) |
| `APPLE_CERTIFICATE_PASSWORD` | the password chosen when exporting the `.p12` |
| `APPLE_SIGNING_IDENTITY` | e.g. `Developer ID Application: Your Name (TEAMID)` |
| `APPLE_API_KEY`, `APPLE_API_ISSUER` | App Store Connect API key ID and issuer ID (for notarization) |
| `APPLE_API_KEY_P8` | the contents of the `AuthKey_<key id>.p8` file |
| or `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID` | an Apple ID with an app-specific password, instead of an API key |

**Renewing the certificate.** Apple issues Developer ID certificates for about a year. The release workflow warns a month
before it expires (and stops with an explanation once it has). Then run `scripts/macos-renew-certificate.sh` on a Mac signed in
to GitHub: it creates the signing request, opens the Apple page and waits for the certificate you download there, adds it to
the keychain and replaces the certificate secrets. Notarization secrets stay as they are.

## Guidelines

- Keep the app fast: nothing should block the hotkey → record → insert path.
- Keep it private: never send data anywhere except the provider the user configured.
- Keep it quiet: surfaces are neutral greys. Colour says something: every voice has its own, blue is what is chosen, switched
  on or due soon, red is a recording and what can't be undone. No pure white surfaces, no icons for decoration.
- One light: whatever listens, records or works shows it with the moon of lines, everywhere. It moves with what it hears, and
  rests when there is nothing to hear.
- Animation explains where something comes from and where it goes, takes a fraction of a second, and never keeps anybody waiting:
  text is typed at once, whatever the strip still shows. Everything works without it (`prefers-reduced-motion`).
- Pictures are for the first start and for who made it, not for the pages people work on.
- Keep it at home: the buttons of the window, the keys and the words are those of each system.
- Keep things together: a setting is where its subject is, once. What goes with a model is beside the model; what hardly
  anybody needs is under *More*. Models on the computer and online ones stand side by side. The sound of a meeting is always
  at the bottom.
- The window has to work in the web view of macOS 12 and of a Linux distribution that is a few years old: no new CSS or
  JavaScript without a way that works there.
- Say it plainly: texts are short, name what happened, and say what to do about it.
- Match the existing code style; run the checks above before opening a PR.
- For UI changes, please include a screenshot, in light and dark.

## Reporting bugs

Please include your OS, desktop environment (and whether you use Wayland or X11), the provider/model you use,
and the output of `RUST_LOG=opendictate_lib=debug opendictate` around the problem — but **remove your API keys** first.
