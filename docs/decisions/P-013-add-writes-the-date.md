# P-013: `add` writes the date of a decision

Summary: `add` writes a `Date:` line into a new record; records without one stay valid.
Status: in-force
Supersedes: -
Superseded-by: -
Date: 2026-12-24
Source: user message (B-016)

## User's words
Asked «Для версии 1.1.0 я бы исправил подсказку про `init` и добавил в `add` дату. **Сделать?** Дата немного изменит формат новых записей, старые останутся рабочими.», the user answered: «да, только делай после окончания работ над 1.0.0».

## Decision
A record created by `add` has the line `Date: <YYYY-MM-DD>` with the day of its creation. Existing records are not changed, and a record without the line is read as before. In the same version, the error about a missing config names `init`.

## Acceptance criterion
A new record holds the `Date:` line with the current day; every command still reads records without it; running a command in a directory without a config gives an error that names `decision-memory init`.
