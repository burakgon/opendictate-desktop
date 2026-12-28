# The work of others

OpenDictate itself is under the [MIT licence](LICENSE). This is about what runs speech models on your computer (a program
that comes with OpenDictate, and models that it downloads when you choose them), about what its window is made with, about
what writes a meeting into a file, and about what else is in the file for Linux.

## The models

They were made by the people below, and converted to GGUF and made smaller (quantized) by the makers of
[transcribe.cpp](https://github.com/handy-computer/transcribe.cpp), who [keep them at Hugging Face](https://huggingface.co/handy-computer).
OpenDictate doesn't change them.

| Model | Made by | Licence |
| --- | --- | --- |
| [Whisper Large v3 Turbo](https://huggingface.co/openai/whisper-large-v3-turbo) | OpenAI | [MIT](https://opensource.org/license/mit) |
| [Whisper Large v3](https://huggingface.co/openai/whisper-large-v3) | OpenAI | [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0) |
| [Whisper Small](https://huggingface.co/openai/whisper-small) | OpenAI | [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0) |
| [Cohere Transcribe 2 Nano](https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano) | Cohere | [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0) |
| [Parakeet Ultra](https://huggingface.co/moondream/parakeet-ultra) | Moondream and NVIDIA | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| [Nemotron 3 Diarization](https://huggingface.co/nvidia/Nemotron-3-Diarization) | NVIDIA | [OpenMDW 1.1](https://openmdw.ai/license/1-1/) |

## The program

`opendictate-engine` is built on [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp), and with it come
[ggml](https://github.com/ggml-org/ggml), [miniz](https://github.com/richgel999/miniz) and
[Silero VAD](https://github.com/snakers4/silero-vad). On Windows, Microsoft's C++ runtime lies next to it. The four are
under the MIT licence:

> Copyright (c) 2026 The transcribe.cpp authors
>
> Copyright (c) 2023-2026 The ggml authors
>
> Copyright 2013-2014 RAD Game Tools and Valve Software
>
> Copyright 2010-2014 Rich Geldreich and Tenacious Software LLC
>
> Copyright (c) 2020-present Silero Team
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
> documentation files (the "Software"), to deal in the Software without restriction, including without limitation the
> rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit
> persons to whom the Software is furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all copies or substantial portions of the
> Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
> WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
> COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
> OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

On Windows, OpenDictate itself uses [png](https://github.com/image-rs/image-png) by The image-rs Developers for the icons of
apps, under the MIT licence or [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0).

## The file for Linux

It brings along what isn't on every computer: [GTK](https://www.gtk.org), [WebKitGTK](https://webkitgtk.org) and
[GStreamer](https://gstreamer.freedesktop.org), `pactl` and `parec` from
[PulseAudio](https://www.freedesktop.org/wiki/Software/PulseAudio/), `xprop` from [X.Org](https://www.x.org), and the
libraries they need. They are those of [Ubuntu 22.04](https://packages.ubuntu.com/jammy/), where their sources are too. Only
the places where they look for each other are different. [gtk-layer-shell](https://github.com/wmww/gtk-layer-shell) 0.10.1 is
built from its source. Most of this is under the GNU Lesser General Public License. The licence of each part lies in the
file, in `usr/share/doc`.

You can look inside, and put other versions of these libraries in their place:

    ./OpenDictate-x86_64.AppImage --appimage-extract
    ls squashfs-root/usr/lib squashfs-root/usr/share/doc
    squashfs-root/AppRun

Where the GTK and WebKitGTK of your computer are as new as these, OpenDictate works with those.

On a system without certificates of its own, OpenDictate recognizes servers with the ones that Mozilla trusts. They come from
[webpki-root-certs](https://github.com/rustls/webpki-roots), under the
[CDLA Permissive 2.0](https://cdla.dev/permissive-2-0/).

What makes one file out of it all is the [runtime of AppImage](https://github.com/AppImage/type2-runtime), under the MIT
licence: Copyright (c) 2004-23 probonopd.

## The window

The window is made with [React](https://react.dev) and [Motion](https://motion.dev). The signs of the services in the settings
were drawn by [LobeHub](https://github.com/lobehub/lobe-icons), and stand for the companies they belong to. The three are under the
MIT licence as well:

> Copyright (c) Meta Platforms, Inc. and affiliates.
>
> Copyright (c) 2024 Motion B.V.
>
> Copyright (c) 2023 LobeHub

## Meetings as files

| What | Made by | Licence |
| --- | --- | --- |
| [Parley](https://github.com/linebender/parley), which sets the text of a PDF | The Parley Authors | [MIT](https://opensource.org/license/mit) or [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0) |
| [HarfRust](https://github.com/harfbuzz/harfrust), which finds the shapes of its letters | The HarfRust and HarfBuzz authors | [MIT](https://opensource.org/license/mit) |
| [krilla](https://github.com/LaurenzV/krilla), which writes the PDF | Laurenz Stampfl | [MIT](https://opensource.org/license/mit) or [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0) |
| [ICU4X](https://github.com/unicode-org/icu4x), which knows where a line may end | Unicode, Inc. | [Unicode 3.0](https://www.unicode.org/license.txt) |
| [rusty_mp3](https://github.com/Remade-With-Rust/remade_ffmpeg_rs), which writes MP3 | Mata Network | [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0) |

The letters in a PDF come from the fonts of your computer. Only the ones that are used are in the file.
