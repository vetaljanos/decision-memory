# P-015: A project can set the language of its decisions

Summary: With `language` set in the config, `add` refuses a record in another language, and the user's words are recorded in translation; without it nothing changes.
Status: in-force
Supersedes: -
Superseded-by: -
Date: 2026-12-25
Source: user message (B-020)

## User's words
Translated from Russian. The user proposed: "All our decisions are in English, and only now and then a few Russian phrases occur that agents for some reason push into them, such as 'user said: yes'. A lone 'yes' does not make a store mixed. I would rather add a way to measure and configure this, and a protection against adding the wrong language: if the configuration says that decisions are written in English and an agent puts in Russian text, refuse it with an explanation." Asked whether the user's words are then to be recorded in translation, with a bare "yes" left out, at the price of the exact wording, the user agreed.

## Decision
- The config key `language` names the language of the records: `en` or `ru`. Without the key every command works as before.
- With the key, `add` refuses a title, summary or body in the other language. The error shows the place and asks for a translation. Text in code spans within a line and in closed code fences is not checked, so that names and interface texts can stay as they are; in doubt text is checked. English terms in a Russian record are fine.
- The user's words are recorded in the language of the records. A bare consent is not recorded as a quote: the record says what the user agreed to. The instructions that `init` writes say so when the key is set.
- `init` measures the language of the existing records without quotes and code and proposes a value; it does not turn the check on by itself. A few phrases in the other language do not make a store mixed.
- Existing records are not changed or refused.
- Languages are told apart by script only: Russian from English, not English from German.
- The search does not depend on the key. Turning off the match by sound for English queries in English stores was measured and brought no gain (B-019), and the user decided to leave the search as it is.

## Acceptance criterion
With `language = "en"`, `add` with a Russian word in the title, summary or body outside code exits with an error that names the place, and writes nothing; the same text inside backticks is accepted. Without the key the same command succeeds. `init` in a project whose records are English apart from quotes proposes `en`.
