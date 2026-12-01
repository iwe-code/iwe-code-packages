# IWE Code packages

This repository publishes official modules, themes and language support for IWE Code. Each directory
under `packages` has an independent version. The store links to exact release assets.

## Theme

Tide provides light and dark coastal palettes. Open Settings and choose Import theme to use its JSON
file. The store also installs compatible themes.

## Build

Run `make check` and `make build` with Rust and Python 3. Package Tide with `python3
tools/package.py iwe-tide`. The command writes the release asset and its catalog record under
`dist`.

Use tag `<package-id>-v<version>` for each release. Upload the asset without changing its bytes.
Submit its generated catalog record to the store.

## Signed packages

The IWE release signer verifies its public key before signing. Set `IWE_MODULE_SIGNING_KEY` through
the project's protected release environment. Pass the reviewed IWE checkout with `--iwe`.

Packages with native components need compiled files under `.build/<target>/`. Pass each supported
platform through `--target`. For example, run `python3 tools/package.py next --target macos-aarch64
--iwe ../iwe`. Use `--unsigned` only for local development archives.

Language packs use separately installed upstream servers. Install the compatible toolchain for the
project. The adapters for Next.js, Django, and Laravel ship native Rust executables.

Read [language support](TOOLS.md) for tool versions and integration checks.

## Publish official packages

Run the **Official packages** workflow on `main`. Select one package or choose `all-signed` for the
language packages and Counter. The batch builds each native target once. Every package receives a
separate release and catalog record.

The workflow signs all selected assets before publishing. GitHub retains the prepared files for
seven days. If publication stops, rerun failed jobs in the same workflow run. The publisher uses the
original signed files to finish incomplete drafts. It checks existing assets and leaves published
releases intact. Submit the published catalog records to the store.
