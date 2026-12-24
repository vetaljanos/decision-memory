# Releasing

The version is the one in `Cargo.toml`, as `MAJOR.MINOR.PATCH` ([Semantic Versioning](https://semver.org)):

- **MAJOR**: something that people or programs rely on breaks, such as a command, an option, the `--json` output, the settings or the record format.
- **MINOR**: something new that breaks nothing.
- **PATCH**: only fixes.

## Steps

1. In a pull request, set `version` in `Cargo.toml` and in the install command of `README.md`, and run `cargo check`, which updates `Cargo.lock`. The pull request also tries the release build. Merge it.
2. Tag the merged commit and push the tag:

   ```sh
   git switch main && git pull
   git tag v1.2.3 && git push origin v1.2.3
   ```

3. The `Release` workflow checks that the tag matches the version, tests and builds every executable, and puts the archives with their checksums into a draft release.
4. Read the draft on the releases page, edit its notes and publish it. Nobody else sees it before that.
