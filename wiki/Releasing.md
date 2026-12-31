# Releasing

How a version of Sway Things gets from `main` to the GitHub release page and the openSUSE Build Service (OBS). The
mechanics behind it (tarball, specs, Debian packaging, package CI) are in [Architecture → Packaging](Packaging.md).

## Overview

Versions follow Semantic Versioning, `0.x` until 1.0. A milestone is a release; closing it means tagging it.

1. A release pull request sets the version and adds the changelog section.
2. After its merge, the maintainer pushes a **signed** tag `vX.Y.Z` on the merge commit.
3. `.github/workflows/release.yml` checks the tag, makes the reproducible tarball and the OBS inputs, builds every
   package from that tarball, attests the files and creates a **draft** release with the notes from `CHANGELOG.md`.
4. The maintainer reviews the draft and publishes it.
5. Publishing makes OBS fetch the release (its `_service`) and build the packages for every repository, and opens an
   announcement of the release in Discussions.

Nothing is public before step 4. If anything fails before that, the tag is deleted, the problem fixed on `main`, and the
tag pushed again.

## Release steps

1. **Ready?** Every issue of the milestone is closed, CI is green on `main` (including the integration matrix and the
   MSRV job), and the Packages workflow is green on `main`, which builds every distribution's package from the tarball
   and tests the install script. No issue of the Distributions workflow is open: OBS builds for the releases its
   [rule](Packaging.md#which-releases-get-packages) names.
2. **Release pull request** from a branch named after the release issue (e.g. `build/89-release-v0-1`):
   - `scripts/bump-version.sh X.Y.Z` sets the version in `Cargo.toml`, both lock files, both specs and the release
     `PKGBUILD` (with its `.SRCINFO`), adds the `<release>` to the AppStream metainfo (dated today, or pass the date as
     second argument) and regenerates the man pages. Commit: `build: set the version to X.Y.Z`.
   - The changelog section `## X.Y.Z (YYYY-MM-DD)` at the top of `CHANGELOG.md`, with the same date as the metainfo.
     `git cliff --unreleased --tag vX.Y.Z --prepend CHANGELOG.md` drafts it from the commits; then it is rewritten for
     users in the style of the earlier sections: a short summary of the release, then grouped descriptions of what
     changed (such as _Pages_ or _Bug reports_, and _Packages_ with the distributions and requirements), not a list of
     commit subjects. Commit: `docs: add the changelog for X.Y.Z`. The section is also the text of the release page:
     `scripts/release-notes.sh` joins its wrapped lines into one line per paragraph and list item, because GitHub shows
     every line break there.
   - README, wiki and roadmap describe the released state. Commit: `docs: describe the X.Y.Z release`.
   - The website describes the released state too: list the pages the release has in
     `website/src/data/released-pages.json` and mark about six of the most telling ones `"gallery": true`, then
     `scripts/update-website-screenshots.sh` takes their screenshots in light and dark (on GTK's Broadway backend; no
     compositor starts). Commit: `docs(website): describe the X.Y.Z release`. The site deploys once the pull request is
     merged.
   - `scripts/check-packaging.sh` (in CI) checks that all versions agree.
3. **Merge** the pull request.
4. **Tag** the merge commit and push the tag:

   ```sh
   git switch main && git pull
   git tag -s vX.Y.Z -m "Sway Things X.Y.Z"
   git push origin vX.Y.Z
   ```

5. **Watch** the _Release_ workflow. The tag rules on GitHub decide who may push a tag, and they are the real guard: a
   tag brings its own workflow and scripts, so nothing in the repository can stop who may push one. Against mistakes,
   _Verify Release_ (`scripts/verify-release.sh`) refuses the tag unless it is annotated and verified, on `main`,
   matches `Cargo.toml`, and has its changelog section and metainfo `<release>`. If a job fails:
   `git push --delete origin vX.Y.Z` and `git tag -d vX.Y.Z` (the ruleset lets the maintainer), fix on `main` through a
   pull request, tag again.
6. **Review the draft** on the releases page: title, notes, and the files (tarball, `.sha256`, both specs,
   `sway-things.dsc`, `debian.tar.gz`, `PKGBUILD`). Download the tarball and check it:

   ```sh
   sha256sum -c sway-things-X.Y.Z.tar.xz.sha256
   gh attestation verify sway-things-X.Y.Z.tar.xz --repo mowi12/sway-things
   ```

7. **Publish** the draft. _Trigger OBS_ runs. It first checks that the workflow made every file of the release for this
   tag (`scripts/verify-release-files.sh`), so a file replaced later stops it. `osc results` in the OBS checkout shows
   the builds, which take about half an hour. A repository that fails only on a flaky test is rebuilt with
   `osc rebuild home:mowi12:sway-things sway-things <repository> <arch>`. _Announce Release_ runs too. It starts a
   discussion in the Announcements category and links it to the release. A draft can't carry the discussion category, so
   the job adds it to the published release. If the job fails, rerun it. A release that already has a discussion keeps
   it.
8. **Afterwards:** install from OBS on at least one distribution (`curl -fsSL https://sway-things.org/install | sh`; the
   script needs nothing per release, as it installs the newest package, and the Packages workflow tests it), close the
   milestone, and pick the next priorities ([Roadmap](Roadmap.md)).
9. **The checksum of the release `PKGBUILD`:** the committed `packaging/aur/sway-things/PKGBUILD` can't hold the
   checksum of a tarball that contains it, so it still has the one of an earlier release. Put the published one in, in a
   pull request (`build(aur): update the checksum to X.Y.Z`):

   ```sh
   checksum=$(gh release download vX.Y.Z --repo mowi12/sway-things --pattern '*.sha256' --output - |
     cut -d ' ' -f 1)
   sed -i "s/^sha256sums=.*/sha256sums=('$checksum')/" packaging/aur/sway-things/PKGBUILD
   scripts/update-srcinfo.sh
   ```

   Don't copy the published `PKGBUILD`: `scripts/make-tarball.sh` added OBS's build counter to it and would add it
   again. Users don't wait for the pull request: the README downloads the published `PKGBUILD`.

## Dry run

To test the workflow without releasing (after changing it): tag the current `main` with `vX.Y.Z-rc.N`, where `X.Y.Z` is
the version in `Cargo.toml`. The workflow runs as for a release, without the changelog and metainfo checks, and creates
a draft **pre-release** with a fixed note; publishing a pre-release never triggers OBS and opens no announcement. Delete
the draft and the tag afterwards.
