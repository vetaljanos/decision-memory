# P-008: Licensed under MIT or Apache-2.0

Summary: The product is dual-licensed: the recipient chooses MIT or Apache-2.0.
Status: in-force
Supersedes: -
Superseded-by: -
Date: 2026-12-23
Source: user message (answer to BACKLOG Q5)

## User's words
Asked «Под какой лицензией публикуем?», the user chose «MIT или Apache-2.0», described as: «Двойная лицензия, обычная для Rust: пользователь выбирает сам. Apache-2.0 добавляет явную патентную лицензию.»

## Decision
The product is published under `MIT OR Apache-2.0`. Dependencies and any distributed model must have licences compatible with that.

## Acceptance criterion
The package metadata says `MIT OR Apache-2.0`, and both licence texts are in the repository and in the released archives.
