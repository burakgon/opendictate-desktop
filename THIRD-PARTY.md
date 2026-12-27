# The work of others

OpenDictate itself is under the [MIT licence](LICENSE). This is about what runs speech models on your computer (a program
that comes with OpenDictate, and models that it downloads when you choose them), and about what its window is made with.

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

## The window

The window is made with [React](https://react.dev) and [Motion](https://motion.dev). The signs of the services in the settings
were drawn by [LobeHub](https://github.com/lobehub/lobe-icons), and stand for the companies they belong to. The three are under the
MIT licence as well:

> Copyright (c) Meta Platforms, Inc. and affiliates.
>
> Copyright (c) 2024 Motion B.V.
>
> Copyright (c) 2023 LobeHub
