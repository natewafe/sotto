# Contributing to Sotto

Sotto is a small project made for a class, based on [Handy](https://github.com/cjpais/Handy) by CJ Pais. **No support or review is promised.** Issues and pull requests may sit unanswered.

If you still want to help:

- **Bug fixes** are welcome. Keep one fix per pull request.
- **New features:** please open an issue first. Sotto stays small on purpose.
- **Translations:** see [CONTRIBUTING_TRANSLATIONS.md](CONTRIBUTING_TRANSLATIONS.md).
- **Bugs in Handy itself** (the parts Sotto did not change) are best reported to [Handy](https://github.com/cjpais/Handy/issues).

## Setting up

See [BUILD.md](BUILD.md). Before you commit, run `bun run lint`, `bunx tsc --noEmit`, `bun run format:check` and `cargo test` (in `src-tauri`).

Use short conventional commit messages: `feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `chore:`.

## Code style

- Rust: `cargo fmt`, `cargo clippy`, handle errors explicitly (avoid `unwrap` in production code).
- TypeScript/React: strict types, no `any`, function components, Tailwind for styling.
- Every user-facing string goes through i18next (ESLint enforces it).

## Licence

By contributing you agree your work is licensed under the MIT licence in [LICENSE](LICENSE).
