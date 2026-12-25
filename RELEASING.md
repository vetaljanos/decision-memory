# Releasing

The version is the one in `Cargo.toml`, as `MAJOR.MINOR.PATCH` ([Semantic Versioning](https://semver.org)):

- **MAJOR**: something that people or programs rely on breaks, such as a command, an option, the `--json` output, the settings or the record format.
- **MINOR**: something new that breaks nothing.
- **PATCH**: only fixes.

## Steps

1. In a pull request, set `version` in `Cargo.toml` and run `cargo check`, which updates `Cargo.lock`. The pull request also tries the release build. Run the [macOS check](#macos-check-of-a-pull-request) on its last commit, then merge it.
2. Tag the merged commit and push the tag:

   ```sh
   git switch main && git pull
   git tag v1.2.3 && git push origin v1.2.3
   ```

3. The `Release` workflow checks that the tag matches the version, tests and builds every executable, and puts the archives with their checksums into a draft release.
4. Read the draft on the releases page, edit its notes and publish it. Nobody else sees it before that.

## macOS check of a pull request

CI checks a pull request on Linux and Windows. It also needs the status `check (macos-local)`, which the owner sets from a Mac. After a push, with the pushed commit checked out, no uncommitted changes, `cargo` on `PATH` and `gh` logged in:

```sh
bash .github/scripts/check-macos.sh
```

The status belongs to one commit, so each new push needs a new run.

The Mac is not connected as a self-hosted runner, because a pull request from a fork of this public repository could then run its code on it. The script runs the code of the checked-out commit on your Mac too, so read a pull request from a fork before you check it.
