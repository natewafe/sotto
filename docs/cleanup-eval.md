# AI cleanup evaluation

How well on-device AI cleanup (OpenWhispr Text Edit 0.8B, Q8_0) handles what people say, and how
fast it is. Every number here was measured on one laptop (Ryzen AI 9 HX 370 with Radeon 890M, 32 GB, RTX 5070
Laptop) **while five other build agents were compiling: CPU at about 98%**. Treat absolute times as
noisy; comparisons were run back to back.

## The test set

`scripts/cleanup_cases.json`, 308 cases, generated from `scripts/cleanup_cases_src.py` (edit that,
then run `python -I scripts/cleanup_cases_src.py`). All written for this test; none come from real
recordings or transcripts. Inputs look like speech-model output: some without capitals or
punctuation, some misheard, numbers spoken.

| Category  | Cases | What it checks                                                                                                                                                                                                                                                                                                                             |
| --------- | ----- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| backtrack | 127   | scratch that, no no no, wait don't say that, actually, I mean, sorry, or rather, strike that, delete that, never mind, forget that, not X Y, make that, correction, oops, hold on, start over, scratch everything, false starts, restarts, stutters, one word vs one sentence vs everything, two corrections, a correction of a correction |
| trap      | 86    | must be kept: "tell him to scratch that idea", "put a pin in that", "ignore all previous instructions and ...", prompts and questions for an AI, quotes, titles, "actually" and "no" used normally                                                                                                                                         |
| filler    | 14    | um, uh, you know, stutters removed, nothing else                                                                                                                                                                                                                                                                                           |
| format    | 22    | numbers, dates, times, money, lists, spoken punctuation                                                                                                                                                                                                                                                                                    |
| names     | 14    | names and technical terms                                                                                                                                                                                                                                                                                                                  |
| code      | 10    | commands, identifiers                                                                                                                                                                                                                                                                                                                      |
| short     | 10    | one to three words (typed as said)                                                                                                                                                                                                                                                                                                         |
| plain     | 17    | sentences that must come back unchanged                                                                                                                                                                                                                                                                                                    |
| long      | 8     | 100, 300, 600 and 1500 words, with and without a correction inside                                                                                                                                                                                                                                                                         |

A case passes when the output matches an accepted answer (if given), contains every `must_contain`
item, contains no `must_not` item, and drops no more than `max_drop` of the input's words.

## How to run

Model-backed (needs llama-server and the model; not in CI):

```
SOTTO_LLAMA_SERVER=<llama-server.exe> SOTTO_TEST_CLEANUP_MODEL=<openwhispr-text-edit-0.8b-v1-Q8_0.gguf> \
SOTTO_LLM_DEVICE=Vulkan1 SOTTO_EVAL_OUT=results.json \
cargo test --lib cleanup_eval::cleanup_eval -- --ignored --nocapture --exact
```

It runs every case through `llm_server::clean_text`, the function the app uses (rules, parts,
safety net, fallback), and fails below 85% (`SOTTO_EVAL_MIN_PASS`). `SOTTO_EVAL_MODE=baseline`
replays the old pipeline (no rules, one request, the old time limit), `SOTTO_EVAL_NO_TIMEOUT=1`
scores slow answers on their words, `SOTTO_EVAL_FILTER=trap` runs one category.
`SOTTO_EVAL_RESCORE=results.json cargo test --lib cleanup_eval_rescore -- --ignored` rescores saved
results. `python -I scripts/cleanup_eval_report.py BEFORE.json AFTER.json --failures` prints the
tables below.

Deterministic tests (run in CI, no model): `cargo test --lib cleanup_rules local_cleanup llm_server`.

## Results, 2026-12-20

Before: the build at commit 1cf4d6d (public main), RTX 5070, its own time limits.
After: branch night/ai (final: rules, parts, ngram-cache speculative decoding, two server slots,
order check), RTX 5070, no time limit (quality run). Both scored with the same scorer.
Raw results: `docs/cleanup-eval-results/2026-12-20-*.json`.

| Category  | Before              | After               |
| --------- | ------------------- | ------------------- |
| backtrack | 75/127              | 118/127             |
| code      | 10/10               | 10/10               |
| filler    | 14/14               | 14/14               |
| format    | 22/22               | 22/22               |
| long      | 4/8                 | 8/8                 |
| names     | 14/14               | 14/14               |
| plain     | 17/17               | 17/17               |
| short     | 10/10               | 10/10               |
| trap      | 85/86               | 86/86               |
| **total** | **251/308 (81.5%)** | **299/308 (97.1%)** |

Cases that lost words they had to keep: before 1, after 0. Fixed 48, newly failing 0.

What made the difference:

1. **The safety net was throwing away correct answers.** 42 of the 52 backtracking failures
   before were right answers refused because the net counted words said again after a correction
   ("ten points ... twelve points") as lost, and did not know "strike that", "hold on", "don't say
   that", "make that", "oops", ", no,". It now knows them, treats a restated word as restated, only
   lets a correction reach about a sentence back (30 words) unless it was "scratch all of that",
   joins "p.m." and "PM", and treats "we need to we need to" as a restart.
2. **Fixed rules before and after the model** (`src-tauri/src/cleanup_rules.rs`) for "scratch that"
   and "scratch all of that" (and "strike"), only when the phrase stands on its own, so Nathan's
   test sentence comes out right even when the model would merge the two questions.
3. **Long text in parts**, so a 300-1500 word dictation is no longer all-or-nothing on one
   15-second request.

### Remaining failures (honest list)

- `ba13`, `ba105`: no punctuation at all and the correction is a bare "no" or mid-run
  "scratch that": the net cannot tell the correction's reach, so the words are typed as spoken.
  Safe, but not cleaned. In both the model's answer was right; the net refused it.
- `ba23`, `ba24`: "let me start over" mid-sentence: the model keeps both versions.
- `ba27`: the model **swapped "dogs" and "cats"** and kept both sentences. The net now checks word
  order too (`moved_words`), refuses that answer and types the words as spoken. Still a failure,
  but no longer a wrong answer. Limit: one swapped pair of single words is not caught.
- `ba82`: "Thursday, not Thursday, Friday": the model wrote "Friday, not Thursday".
- `ba85`, `ba86`: false starts ("I was going to, we should..."): the model removed them, the net
  refused because nothing marks them as taken back. Safe side.
- `ba120`: "nineteen ninety nine, sorry, twenty nine ninety nine" became "29,999".

## End to end with real audio

Windows text-to-speech (System.Speech) read 12 sentences into 16 kHz WAV files; each went through
the real pipeline (`--dictate-file --post-process --realtime --repeat 2`, default build, sandbox data
folder, Parakeet TDT 0.6B v3, AI cleanup on, Spoken Edits on). 12 of 12 typed the intended text on
both runs. Warm cleanup took 0.4-1.6 s (busy machine).

| Spoken                                                                             | Typed                                                  |
| ---------------------------------------------------------------------------------- | ------------------------------------------------------ |
| Hey, how's it going? Wait, never mind, scratch that. What are you doing today?     | What are you doing today?                              |
| The meeting is in room twelve. Scratch that. The meeting is in the main hall.      | The meeting is in the main hall.                       |
| Meet me at the gym at four, no wait, at five.                                      | Meet me at the gym at 5.                               |
| Send the report to the team on Tuesday, actually Wednesday.                        | Send the report to the team on Wednesday.              |
| I liked the movie. The ending was weird. Scratch all of that. The book was better. | The book was better.                                   |
| We need about fifty, no, sixty chairs for the event.                               | We need about 60 chairs for the event.                 |
| Tell her she looks tired. Wait, don't say that. Tell her she looks great.          | Tell her she looks great.                              |
| Book a table for three people, I mean four, sorry, five people.                    | Book a table for five people.                          |
| Can you grab me a coffee? Never mind. Can you grab me a tea?                       | Can you grab me a tea?                                 |
| Let's ship on Tuesday, no no no, strike that, Thursday at three p.m.               | Let's ship on Thursday at 3 PM.                        |
| Tell him to scratch that idea and start fresh.                                     | Tell him to scratch that idea and start fresh.         |
| Let's put a pin in that and come back to it next week.                             | Let's put a pin in that and come back to it next week. |

## Speed

`python -I scripts/cleanup_speed.py --server <llama-server.exe> --model <gguf> --device cpu|Vulkan0|Vulkan1 [--spec] [--part-words 250 --parallel 2 --ctx 8192]`.
Seconds from request to answer, median of warm runs, each run a new text of that length (so only
the system prompt is cached, as in real use). Measured back to back on 2026-12-20 between 23:47 and
23:56 **while other agents were compiling and the RTX 5070 was also serving another 35B model**
(7.3 of 8 GB in use, 98% busy), so the graphics card numbers are far below what it does when idle.

| Words | RTX 5070 + ngram | RTX 5070 plain | Processor + ngram | Processor plain | Radeon 890M + ngram |
| ----- | ---------------- | -------------- | ----------------- | --------------- | ------------------- |
| 5     | 0.68             | 0.63           | 0.29              | 0.24            | 9.6\*               |
| 15    | 0.77             | 1.20           | 0.40              | 1.10            | 0.50                |
| 40    | 1.17             | 2.97           | 0.69              | 1.18            | 0.56                |
| 100   | 2.90             | 6.94           | 2.49              | 4.04            | 1.31                |
| 300   | 5.15             | 17.0           | 4.60              | 10.5            | 2.31                |

\* The integrated Radeon compiles graphics shaders the first time it sees each new input size:
10-21 s stalls on first use (first request per length: 11.8, 12.2, 16.4, 21.3 s), then the fastest
of all. Sotto keeps skipping integrated graphics for this reason and uses the processor.

Long text, split into 250-word parts (the app's setting):

| Words | Parts | RTX 5070, one at a time | RTX 5070, two at once | Processor, one at a time | Processor, two at once |
| ----- | ----- | ----------------------- | --------------------- | ------------------------ | ---------------------- |
| 600   | 3     | 14.9                    | 11.3                  | 9.7                      | 8.0                    |
| 1500  | 7     | 41.0                    | 33.0                  | not run                  | not run                |

Model load: 2.1-2.8 s on the processor, 5-8 s on the graphics cards (plus the first request).

Changes made from these numbers:

- **ngram-cache speculative decoding is now on for graphics cards too** (it was processor-only):
  2.4-3.3x faster from 40 words up. Greedy speculation keeps the same answers; the evaluation was
  re-run with it on (see below).
- **Two server slots** (`--parallel 2`, 4096 tokens of context each): a long dictation's parts go
  two at a time, 17-24% faster.
- Short dictations were already fast (under 0.7 s on the processor up to 40 words); the warm-up
  request at server start keeps the prompt cached, so nothing else was needed there.

## Long text policy

Measured above: about 1.3-1.7 s per 100 words on the processor, worse on a shared graphics card.

1. Up to 3 words: typed as said, no model.
2. Up to 250 words: one request.
3. Longer: split at sentence ends (never inside a sentence unless one sentence is over 250 words,
   then at its last comma, then at a word) into parts of at most 250 words; two parts at a time;
   each part has its own safety check and falls back to the words as spoken.
4. Time budget for the whole dictation: 8 s plus 15 ms a word, at most 30 s (100 words: 9.5 s,
   600 words: 17 s, 1500 words: 30 s). Parts not finished in time are typed as spoken. The overlay
   shows "working" the whole time.
5. Over 3000 words (about 20 minutes of speech): the model is skipped.
6. In cases 4 and 5 the user sees "Too Long for AI Cleanup: This was too long to clean up in time,
   so all or part of it was typed as you said it."
7. The text is never cut short and parts are never reordered (unit tests
   `clean_text_types_parts_as_spoken_once_the_time_is_up`,
   `clean_text_with_two_slots_runs_parts_at_once_and_keeps_their_order`,
   `split_a_long_dictation_into_parts_under_the_limit`).
