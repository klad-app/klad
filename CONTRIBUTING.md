# Contributing

Thank you for looking. klad is young and changes fast; issues with a drawing that shows the problem are the most useful thing you can send.

## Before you start

- Bugs: open an issue with what you did, what you saw (run the command again with `KLAD_BACKTRACE=1` for the details of an error), `klad --version`, your OS, and if you can the `.klad` folder (zipped) or the commands that make it.
- Larger changes: open an issue first, so we can agree on the shape before you build it.
- Something you made with klad: send it in through the "Made with klad" issue form, and it can go in the gallery on klad.studio. The site reads the form's answers by their headings, so a change to a field's label there goes together with `scripts/lib/showcase.mjs` in klad-site.
- Security problems: see `SECURITY.md`, not the issue tracker.

## Building

- Rust through [rustup](https://rustup.rs); `rust-toolchain.toml` picks the version. [`just`](https://github.com/casey/just) runs the recipes.
- macOS: the Xcode command line tools. Linux: `pkg-config`, `libfreetype-dev`, `libfontconfig1-dev`, `libxkbcommon-dev` and `libwayland-dev`. Windows: Visual Studio's C++ build tools. The `build` workflow builds and runs the tests on Linux and Windows on every push to `main`; on a Mac, run `just test` yourself.
- The first build downloads a prebuilt Skia for your platform (`skia-bindings` does this), so it needs network once.
- `just build` counts the patch version up and builds `klad` and `klad-editor` for this machine (`just build minor`, `just build major`; `just compile`, or `just` on its own, builds without counting up), `just test`, `just lint`. They build into `target/` on macOS and `target/linux` on Linux, so one checkout can be built from both. `just audit` needs [`cargo-deny`](https://github.com/EmbarkStudios/cargo-deny) and [`cargo-about`](https://github.com/EmbarkStudios/cargo-about) (`cargo install cargo-deny --locked` and `cargo install cargo-about --locked --features cli`).
- The editor is `klad open`, or `klad-editor` on its own (the app on a Mac, the program to start on Windows). `cargo build --no-default-features -p klad-cli` builds `klad` without the editor, for servers. Its panels are tested headless with `egui_kittest`; `cargo test -p klad-app -- --ignored editor_picture` (the editor with a sample drawing on its canvas), `start_pictures` and `just ui-pictures` write pictures of the UI to `scratch/ui/`.

## The rules the code follows

These come from `CLAUDE.md`, which is also the guide for coding agents working on the repository.

- No comments in code except `// TODO:`. Names and small functions carry the meaning.
- Iterator chains where they read better than loops; plain loops in hot pixel code where they are clearer or faster.
- Determinism: `core`, `brush` and `render` give the same pixels on every machine. Transcendental math goes through `libm`, randomness through the seeded `klad_core::rng`, no clock, no `HashMap` order in output, parallelism only over independent tiles or rows. A change that moves a sample's hash says why.
- Drawings never break: a format change bumps the format version (`klad/N`) and adds a migration, so older `.klad` drawings open unchanged, and updates `docs/format.md`. A migration converts, it never drops: what a drawing holds survives every later version. (`klad/4` dropping the rigs of `klad/1` to `klad/3`, before 1.0, was the last exception.) `tests/formats/` holds drawings saved by each release with their frame hashes; the test opens them all, and a change that makes one render differently is fixed, or listed in `tests/formats/accepted.txt` (`<version>/<bundle> <frame> <new hash>`) and in the release notes.
- Dependencies are permissive only (MIT, Apache-2.0, BSD, ISC, Zlib and the others in `deny.toml`). Adding one means `just audit` passes and `just notices` regenerates `THIRD-PARTY-NOTICES.md` in the same change.
- Every feature has a CLI form and an editor form: a new command or op also gets its place in the editor, and an editor feature gets its command or op, with tests on both sides. The ops that draw from shapes (`ink`, `light`, `hatch`, `paint`, `scatter`) are the exception and stay CLI only.
- New behaviour comes with tests in the crate that owns it. `just lint` and `just test` are clean before a pull request.
- No em-dashes in docs or messages; every doc in `docs/` starts with a `_Last updated:_` line.
- Guides in `docs/guide/` are short how-to pages: one task per section, titled as the goal, done the shortest way in numbered steps, under about 300 words a page, with no catalogues of options.

## Sending a change

1. Fork, branch from `main`, keep the change to one thing.
2. `just lint`, `just test` and `just audit` pass.
3. Describe what changed and how you checked it; for anything visual, attach a render (`klad render`) before and after.
4. The first time, the CLA assistant asks you in the pull request to sign the contributor licence agreement (`CLA.md`): reply to the pull request with the sentence it gives, and that covers every later change. Under it your contribution is licensed to Indicode for inclusion in klad and in the builds of klad it sells; you keep the copyright to your work.

klad is source-available, not open source (`LICENSE`): its licence lets you send changes to Indicode to propose them, so a fork on GitHub for pull requests is fine; publishing klad or builds of it elsewhere is not. `docs/format.md`, `docs/cli.md`, `docs/skill/` and `crates/client/` are MIT (`LICENSE-MIT`); `klad-client` depends on nothing in the other crates, so it stays MIT on its own.

## Releases

The Mac and Windows builds are sold on klad.studio. A purchase emails a link to the builds, which sit in a private bucket; Linux is built from source. Every release makes klad twice for each platform: the full app, and a free trial of the same version (`docs/trial.md`). The bucket has a list for each: `releases.json` serves the people who bought klad, `releases-trial.json` the trial, and a file goes into the one its name says (`klad-...` or `klad-trial-...`). GitHub has the release notes, not downloads.

`just release` does all of it on a Mac, from the branch to release or from `main`:

1. `just bump` (or `just bump minor`, `just bump major`) raises the version. Add its section to `CHANGELOG.md` and commit.
2. `just release check` looks at everything a release needs (the version, git, `gh`, the keychain, Apple, the bucket) and changes nothing.
3. `just release` does the same checks, shows the release notes and asks for the version once. Then it runs on its own and keeps the Mac awake; leave the lid open and the power in. It opens the pull request, runs `just lint` and `just test`, merges once GitHub's check passes, builds, signs and notarises the app and its trial, waits for the tests of `main` on Linux and Windows, publishes both disk images, the trial first, pushes the tag and waits for the `release` workflow. A Mac trial that does not build, sign or publish stops the release before the tag. The Windows builds start from the tag, so a Windows trial that fails stops there: neither installer is published and GitHub gets no release until the workflow is run again. A notification says when it is out or where it stopped. Run it again after a fix: what is done stays done. The log is `dist/release-x.y.z/release.log`.
4. Redeploy klad.studio.

It needs GitHub's `gh` (`brew install gh`, `gh auth login`). The same by hand, and what each step does:

1. `just build minor` (or `major`) sets the release's version; move the changes under "Unreleased" in `CHANGELOG.md` to a section `## x.y.z (date)` with that version (or date a section written ahead, like `## 1.0.0 (to come)`). A section opens with a few lines for people deciding whether to update, then Added, Changed and Fixed; `just notes x.y.z` prints it as the release and the update notice will show it. `just formats x.y.z` saves seven samples with their hashes into `tests/formats/x.y.z/` (after `just samples`; `packaging/formats.sh <klad> x.y.z <folder>` takes them from another folder, laid out as `<name>/<name>.klad`). Commit.
2. On a Mac: `just test` (CI runs on Linux and Windows only), then `just app` builds the app (Apple silicon and Intel in one) and its disk image, signed and notarised with the keychain profile (`KLAD_SIGN=0` for an unsigned build for yourself). `just app trial` then builds the trial (`dist/trial/klad.app` and `dist/klad-trial-x.y.z-macos.dmg`); it needs the full app of the same commit, which makes its samples, because the trial's own `klad` would use up trial days on this Mac. `just publish` puts the full disk image in the bucket and adds it to `releases.json`, which the site's download page reads; `just publish x.y.z trial` does the same for the trial and `releases-trial.json`. It uploads with the bucket's upload key (KLA-492), from the variables `R2_ACCOUNT_ID`, `R2_BUCKET`, `R2_ACCESS_KEY_ID` and `R2_SECRET_ACCESS_KEY` or, on a Mac, from the keychain: store each once with `security add-generic-password -s klad-r2 -a R2_ACCOUNT_ID -w` (it asks for the value). Once per Mac, `just update-key` makes the key that signs updates: the public half goes into `packaging/macos/sparkle-key.txt` (commit it; `just app` stops without it), the private half stays in the keychain and `just publish` signs the disk image with it, so klad on people's Macs installs it. Keep a copy of the private half (`generate_keys -x`, the command prints where); without it, installed copies take no update signed with another key. `KLAD_SITE=https://klad-dev.atelier-schaaf.be just app` makes a build that looks for updates on the dev site.
3. Tag `vx.y.z` and push the tag. The `release` workflow runs the checks and publishes that changelog section as the release notes, which the editor's update check reads. With the repository variable `WINDOWS_RELEASE` set to `yes` (Settings > Secrets and variables > Actions > Variables), it first builds the Windows version, its trial and an installer for each, signs them, installs the trial and then the full app over it on the runner, while an agent is still connected to the trial, uninstalls, and puts each installer in the bucket and in its own list next to the disk image. Without it, a release is for the Mac only.

To try the way into the bucket without a release, give a version with a dash: `gh workflow run release.yml -f version=0.0.0-test.1` builds, tries and puts both Windows installers under `0.0.0-test.1/` in the bucket, and `just publish 0.0.0-test.1` (and `just publish 0.0.0-test.1 trial`) does the same with the disk images. A version with a dash never changes `releases.json` or `releases-trial.json` (the site lists `x.y.z` versions only) and makes no GitHub release. The Windows builds of such a run mark their reports `synthetic`; for a disk image, build it with `KLAD_SYNTHETIC=1 just app`. `just unpublish x.y.z` takes a version out of both lists again, so neither the download page nor the updates list it; its files stay in the bucket until you delete them in the Cloudflare dashboard.
