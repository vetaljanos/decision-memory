# P-001: The application is written in Rust

Summary: The decision-memory application is implemented in Rust, because its main audience is other people, who must be able to install it without a language runtime.
Status: in-force
Supersedes: -
Superseded-by: -
Date: 2026-12-23
Source: user message

## User's words
«rust подтверждаю.»

On the audience: «для моих агентов и самое главное - других людей. Я вижу, что приложение работает и мои последователи, которые следят за моими АИ экспериментами, хотят получить эту систему.»

## Decision
The application is implemented in Rust and distributed as a native executable. The existing Python tool is the behavioural reference, not a dependency.

Alternatives considered: TypeScript (needs Node on the user's machine), Python (needs `uv` and a recent Python), Rattle (rejected by the user as too experimental).

## Acceptance criterion
A user can run the released executable without Python, Node or a Rust toolchain installed.
