# Captured cases

Frozen inputs captured from specify-core 0.2.x (Python, `/Users/paul/repos/specify-core` at the
revision each `meta.json` names), read by the Rust tests through `tests/common`. They are inputs,
not expected values: no test compares the engine's output with Python's. The capture tool and
the ledger of judged differences were removed on 2026-11-29 (git history has both), so these
files are not recaptured; a case that is no longer needed is deleted.

## Cases

One directory per case, every artifact gzipped JSON (`<name>.json.gz`, keys in Python's order):

| Case | Input |
|---|---|
| `parts/<stem>` | `tests/fixtures/parts/<stem>.step` (built by `tools/make_parts.py`) |
| `nist/<stem>` | `tests/fixtures/nist/<stem>.stp.gz` (see its README) |
| `corpus/<subdir>/<stem>` | `$QUIDDITY_CORPUS/<subdir>/<file>`, not committed; `.gz` dropped from the name |
| `<file case>#<k>` | part `k` of a file of several parts, as OpenCascade numbered them |

CI runs the committed cases and the corpus files `tests/common/corpus.rs` selects;
`SPECIFY_CORPUS_ALL=1` selects every captured corpus case locally, and
`QUIDDITY_CORPUS_REQUIRED=1` requires the selected files. A `.gz` input is decompressed before it
is read; `meta.json` has the sha256 of both, and the analysis binding's `source_sha256` is the
decompressed file's (`tests/oracle_harness.rs` checks every case against its input).

What each case holds:

- `meta`: `case`, `kind` (`parts`, `nist`, `corpus`), `input` (relative to the kind's root),
  `input_sha256`, `decompressed_sha256` (a `.gz`), `part`, `parts` (how many), the base
  `answers` (`{"part.material": "steel"}`), the capture's versions and command.
- `analysis`: `api.analyse` of the part (for a file of several parts, the file's own is the
  refusal and each part's is in `<case>#<k>`). Tests use it as an input to the rules
  (`tests/rules.rs`, `tests/same_as.rs`, `tests/rule_sources.rs`, ...), so the rules are
  checked independently of recognition; `tests/oracle_harness.rs` checks that the corpus
  selection covers every feature family these record.
- `written.step.gz` (synthetic and NIST cases): the file 0.2.x wrote with the base answers and
  defaults, its FILE_NAME time stamp fixed. `tests/existing.rs`, `tests/resume.rs` and
  `tests/cross_engine.rs` reopen them; `readback` is 0.2.x's own read-back of each, whose stored
  answers `tests/resume.rs` reads.
- `apply` (parts/wrapped, corpus/gramel/string_post, nist/nist_ctc_05_asme1_ap242): 0.2.x's
  accept-defaults intent, written again by tests of the writer's handling of old intents.
- `serve` (synthetic only): one session through `serve.reply`; `tests/cli.rs` sends its
  requests to `specify-pmi serve` and compares each reply with the library's.

## Scenarios

`scenarios/<name>.json`: `{case, answers, why, from}` (and `write`: `"with answers"` or
`"without answers"` when the test writes the file), answer sets transcribed from specify-core's
tests. `tests/rule_sources.rs` asks their questions. 15 answer a corpus case whose input is not
committed (`grep -l '"case": "corpus' scenarios/*.json`).

## Normalisations

- The input's path is written `{input}`, any output path `{output}`.
- Non-finite floats are `{"$float": "NaN" | "Infinity" | "-Infinity"}` (Python's bare tokens are
  not JSON).
- In serve transcripts a failure's `trace` is `(omitted)`.
- A Python refusal or crash is recorded as `{error: class, message}`.
