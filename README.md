# QIWE Code packages

This repository publishes official modules, themes and language support for QIWE Code. Each
directory under `packages` has an independent version. The store links to exact release assets.

The packager accepts `qiwe-counter` and `qiwe-tide` alongside `iwe-counter` and `iwe-tide`. Each
pair produces the same package ID and tag. New release filenames use the QIWE names. Existing
installations retain their IDs. The current catalog uses `.qiwe-module` and `.qiwe-language`.

The GitHub rename preserves repository history, release tags, attached files and signatures. Current
catalog records use the canonical repository URL. Historical records stay attached to their original
releases. Migrated tags also carry `<tag>.qiwe.catalog.json` with the current asset URL.

## Theme

Tide provides light and dark coastal palettes. Open Settings and choose Import theme to use its JSON
file. The store also installs compatible themes.

## Build

Run `make check` and `make build` with Rust and Python 3. Package Tide with `python3
tools/package.py qiwe-tide`. The command writes the release asset and its catalog record under
`dist`.

Use tag `<package-id>-v<version>` for each release. Upload the asset without changing its bytes.
Submit its generated catalog record to the store.

Language packages specify exact dependency versions. When a dependency changes, update the dependent
package's version and profile together. Check indirect dependencies before signing the catalog.

## Signed packages

The QIWE Code release signer verifies its public key before signing. Set `QIWE_MODULE_SIGNING_KEY`
through the project's protected release environment. Pass the reviewed QIWE Code checkout with
`--qiwe`. Existing scripts can still use `--iwe`. The workflow also accepts the existing
`IWE_MODULE_SIGNING_KEY` secret.

Packages with native components need compiled files under `.build/<target>/`. Pass each supported
platform through `--target`. For example, run `python3 tools/package.py next --target macos-aarch64
--qiwe ../qiwe`. Use `--unsigned` only for local development archives.

When packaging a portable profile with a native dependency, pass the dependency's published targets.
The store offers the profile on those platforms.

Official packages use the six targets distributed by QIWE Code. CI also builds and tests Linux ARM64
binaries for local packaging. Published dependencies determine which targets a package can
advertise.

Language packs use separately installed upstream servers. Install the compatible toolchain for the
project. The adapters for Next.js, Django, Laravel, and Symfony ship native Rust executables.

Read [language support](TOOLS.md) for tool versions and integration checks.

## Publish official packages

Run the **Official packages** workflow on `main`. Select one package or choose `all-signed` for the
language packages and Counter. The batch builds each native target once. Every package receives a
separate release and catalog record.

The workflow signs all selected assets before publishing. GitHub retains the prepared files for
seven days. If publication stops, rerun failed jobs in the same workflow run. The publisher uses the
original signed files to finish incomplete drafts. It checks existing assets and leaves published
releases intact. Submit the published catalog records to the store.

### Restore the signing credential

The maintainer keeps the private key at `~/.config/iwe/release-signing/module-release-ed25519.pem`
with file mode `0600`. Restore the GitHub Actions secret in the `releases` environment:

```sh
gh secret set QIWE_MODULE_SIGNING_KEY --repo qiwe-code/qiwe-code-packages --env releases < "$HOME/.config/iwe/release-signing/module-release-ed25519.pem"
```

If the backup is unavailable, add a new trusted public key to QIWE Code and retain the previous
public key. Release the editor with both public keys. Pin the release workflow to that reviewed
editor commit. Set each newly signed package's `minAppVersion` to the first compatible editor
release.

### Apple Silicon verification

The Intel macOS runner cross-compiles the ARM64 release binaries and Rust tests with Apple's SDK.
The Apple Silicon workflow downloads and executes those exact artifacts on a native Mac. It checks
the archive hashes, Mach-O CPU type, Counter interactions and framework navigation.

If GitHub cannot assign an ARM64 runner, check out the build's exact commit on an Apple Silicon Mac.
Sign in with GitHub CLI. Run `python3 tools/macos_arm.py verify RUN_ID`. The command verifies the
official workflow, repository, branch and commit before running the downloaded files.

For a release, supply the printed `sha256:...` as the optional `verified-arm-digest` workflow input.
The publisher matches it against GitHub's artifact digest for the selected successful build. Without
a digest, the release workflow runs the native checks on a hosted Apple Silicon runner. The release
signer authenticates the packages in both paths.
