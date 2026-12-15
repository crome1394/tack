# Contributing

Thanks for helping with Tack.

1. Build with `make`, run with `cargo run -- shot.png`.
2. Before sending a change, run `make check` (rustfmt, clippy with warnings
   as errors, and the tests).
3. Keep modules small and focused: see the layout in [AGENTS.md](AGENTS.md).
4. Run external programs with an argument list, never through a shell.
5. Add a line under a new `Unreleased` heading in [CHANGELOG.md](CHANGELOG.md).
6. Changed how the capture overlay looks? Run `scripts/screenshots.sh` to
   remake its screenshots in `docs/screenshots` (needs `gtk4-broadwayd`,
   part of GTK 4, and ImageMagick).

Bugs and ideas are welcome as issues. Please include your compositor, GTK
version, and the command you ran.

## Releasing

1. Set the version in `Cargo.toml`, run `cargo build` to update
   `Cargo.lock`, and change the version in the README badge, the download
   commands in the README and [docs/install.md](docs/install.md), and
   `packaging/arch/PKGBUILD`.
2. Rename `Unreleased` in the changelog to `[X.Y.Z] - date`.
3. Commit, push, then tag: `git tag vX.Y.Z && git push origin vX.Y.Z`.

The Release workflow then builds Tack on Debian 13 (with gtk4-layer-shell)
and Ubuntu 24.04 (without), packs both with `scripts/dist.sh`, and
publishes a GitHub release whose notes are that version's changelog
section. It stops if the tag and `Cargo.toml` disagree. Run it by hand
(Actions → Release → Run workflow) to build the download without
releasing it.
