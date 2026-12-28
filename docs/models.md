# Models, and what they cost

Two kinds of work are done by models: turning **speech into text**, and working with the **text** (tidying up, commands, summaries). You choose for each where it is done: the models stand on *Home*, *Meetings* and *Commands*, and a click changes them. Keys and sign-ins are under *Settings, Accounts*.

**Speech can stay on your computer.** Choose *On this Mac* (or *On this computer*) and a model: it is downloaded once, tried out, and from then on dictations and meetings are written down without an account, a key or the internet. That can be all: without a model for the text, what you say is typed as you said it, and meetings aren't summed up. [More about these models](#speech-models-on-your-computer)

**Speech can go to an online service.** That is quick on any computer, and there is nothing to download. You enter a key once, and it is tried before it is kept.

**The text can run on your ChatGPT plan.** With Plus or Pro, choose *Continue with ChatGPT*: OpenDictate then uses the plan instead of an API key, through the way OpenAI provides for open-source apps. You can see and limit its share in ChatGPT's settings. Turning speech into text isn't part of the plan.

## What we suggest

Prices are those at [OpenRouter](https://openrouter.ai) in December 2026, where one key is enough for all of them.

| For | Model | What it costs, and how long it takes |
| --- | --- | --- |
| Dictation | `openai/gpt-transcribe` | about $0.30 per hour of speech, 1.0 s for a sentence or two |
| | `microsoft/mai-transcribe-2.5` | $0.10 per hour, 1.1 s |
| | `mistralai/voxtral-mini-transcribe-3-1` | $0.20 per hour, 0.9 s |
| | `openai/whisper-large-v3-turbo` | $0.02 per hour, 1.4 s |
| Meetings | `microsoft/mai-transcribe-2.5` | $0.10 per hour, tells voices apart |
| Tidying up, commands | ChatGPT plan, or `anthropic/claude-haiku-5.5` | part of the plan, or a fraction of a cent each |
| Summaries | ChatGPT plan, or `anthropic/claude-sonnet-5.6` | part of the plan, or some 15 cents for an hour-long meeting |

The times are medians of twelve short dictations over a home connection, in English and Turkish.

Telling voices apart takes a model that can do it. There are several at OpenRouter and at Mistral, and one that runs on your computer. OpenAI has one as well, but [shuts it down](https://developers.openai.com/api/docs/deprecations) on 26 February 2027.

## Speech models on your computer

| Model | Download | Languages | Good for |
| --- | ---: | :---: | --- |
| Whisper Large v3 Turbo | 620 MB | 99 | the best choice where the graphics chip is strong, as in Macs with Apple silicon |
| Cohere Transcribe 2 Nano | 386 MB | 14 | accurate, and quick without a graphics chip, too |
| Parakeet Ultra | 550 MB | 25 | European languages, quick without a graphics chip, too |
| Whisper Small | 270 MB | 99 | little room and a slow computer; it got twice as many words wrong as the large ones in our test, in Turkish |
| Whisper Large v3 | 1.2 GB | 99 | difficult recordings, when there is time |

Nine seconds of speech take 0.05 to 0.35 seconds on an M5 Max. On its processor alone, the two large Whisper models take six to seven seconds and the other three about one, and most processors are slower than that. OpenDictate looks at what your computer has and recommends one.

For meetings a second, small model comes along (Nemotron 3 Diarization, 109 MB). It tells the voices apart.

The models use the graphics chip through Metal on Macs with Apple silicon, and through Vulkan on Windows and Linux; its driver usually brings that along. Without one, the processor does the work. After twenty minutes without speech they are taken out of memory again. Who made them, and under which licences: [THIRD-PARTY.md](../THIRD-PARTY.md).

## The text on your own computer, too

Under *Settings, Accounts*, choose *Add address* beside *Your own server*, and enter the address of anything that implements the OpenAI API:

- for text, anything with `POST /v1/chat/completions`, such as Ollama (`http://localhost:11434/v1`), LM Studio (`http://localhost:1234/v1`), llama.cpp or vLLM;
- for speech, if you would rather use a server than what OpenDictate brings along, anything with `POST /v1/audio/transcriptions`, such as [speaches](https://github.com/speaches-ai/speaches) (faster-whisper), LocalAI or a whisper.cpp server.

Long meetings are read in smaller parts then, so that they fit into the memory of such models. For questions about all of your meetings they need more of it than Ollama gives them by default: start it with `OLLAMA_CONTEXT_LENGTH=16000`. Whisper on a server doesn't tell voices apart: in a call you still see what you said and what the others said.
