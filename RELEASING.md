# Releasing

One version number covers everything Brine publishes:

| What | Where | Name |
| --- | --- | --- |
| The `brine` command | crates.io | `brine-cli` (with `brine-core`, its library) |
| Rust SDK | crates.io | `brine-test` |
| Vitest SDK | npm | `brine-test` |
| Go SDK | the Go module proxy, from a git tag | `github.com/devenjarvis/brine/packages/brine` |
| Prebuilt `brine` binaries | GitHub releases | `brine-vX.Y.Z-<target>.tar.gz` / `.zip`, each with a `.sha256` |

[`.github/workflows/release.yml`](.github/workflows/release.yml) publishes all of
them when a `vX.Y.Z` tag is pushed. Go needs no account: the workflow pushes the
module's own tag (`packages/brine/vX.Y.Z`) and pkg.go.dev picks it up.

## One-time setup

### 1. Accounts

- **crates.io**: sign in at <https://crates.io> with your GitHub account (it
  has no separate sign-up), then verify your email under *Account Settings*.
  crates.io will not publish until the email is verified.
- **npm**: sign up at <https://www.npmjs.com/signup> and turn on two-factor
  authentication (*Account > Two-Factor Authentication*).

### 2. The `release` environment

In the repository: *Settings > Environments > New environment*, named
`release`. The publishing jobs run in it, so you can add **required reviewers**
(each release then waits for your click before anything is published) and keep
the first-release tokens below as environment secrets instead of repository
secrets.

Optionally, add a tag ruleset (*Settings > Rules > Rulesets > New tag ruleset*,
target `v*`) that only lets you create those tags.

### 3. Tokens for the first release only

Trusted publishing (no stored token; the registry trusts this repository's
workflow) can only be set up for a package that already exists, so the first
release uses short-lived tokens:

- **crates.io**: *Account Settings > API Tokens > New Token*, scopes
  `publish-new` and `publish-update`, crate pattern `brine-*`, expiring in a
  few days. Save it as the `CARGO_REGISTRY_TOKEN` secret of the `release`
  environment.
- **npm**: *Access Tokens > Generate New Token > Granular Access Token*,
  read and write on all packages (`brine-test` does not exist yet, so it cannot
  be picked), **bypass two-factor authentication** checked (CI cannot type a
  code), expiring in a few days. Save it as the `NPM_TOKEN` secret of the
  `release` environment.

### 4. Packaging checks on every PR (recommended)

Add this job to `.github/workflows/ci.yml`, so a change that breaks packaging
or leaves a version string behind fails its PR, not the release:

```yaml
  # What the release workflow publishes: every version string agrees, the crates
  # package and build from their .crate files, and the npm package builds.
  package:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          persist-credentials: false
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2
      - run: scripts/set-version.sh --check
      - run: cargo publish --workspace --locked --dry-run
      - uses: actions/setup-node@v4
        with:
          node-version: 22
      - run: npm ci --legacy-peer-deps && npm pack --dry-run
        working-directory: packages/vitest
```

## Cutting a release

1. Set the version everywhere, in a PR:

   ```bash
   scripts/set-version.sh 0.2.0     # Cargo.toml and Cargo.lock, package.json and its lock, the SDKs' version strings
   ```

   (The first release is `0.1.0`, which is already set.) The release refuses a
   tag whose versions disagree; with the `package` job below in CI, so does every PR.

2. Merge it, then dry-run the release from main: *Actions > Release > Run
   workflow*. It runs the tests, packages the crates and the npm package, and
   builds every binary, and publishes nothing.

3. Tag the merged commit on main and push the tag:

   ```bash
   git switch main && git pull
   git tag v0.2.0 && git push origin v0.2.0
   ```

   The workflow checks that the tag matches every version string and is on
   main, runs the tests, builds the binaries, publishes the crates (in
   dependency order) and the npm package, then creates the GitHub release with
   the binaries and pushes `packages/brine/v0.2.0`.

A tag with a pre-release part (`v0.2.0-rc.1`) publishes to npm's `next`
dist-tag and marks the GitHub release a pre-release.

If a job fails, fix the cause and re-run the failed jobs. Each publishing step
skips what is already published. A version can never be re-published to
crates.io or npm, so a broken release is fixed with a new patch version.

## After the first release: trusted publishing

Once `0.1.0` is out, switch both registries to trusted publishing and delete
the tokens:

- **crates.io**: for each of `brine-test`, `brine-core` and `brine-cli`:
  *Settings > Trusted Publishing > Add*, GitHub, owner `devenjarvis`,
  repository `brine`, workflow `release.yml`, environment `release`.
- **npm**: `brine-test` > *Settings > Trusted Publisher* > GitHub Actions,
  owner `devenjarvis`, repository `brine`, workflow `release.yml`,
  environment `release`. Then, under *Publishing access*, choose to require
  two-factor authentication and disallow tokens.
- Delete the `CARGO_REGISTRY_TOKEN` and `NPM_TOKEN` secrets, and revoke both
  tokens on the registries. The workflow uses trusted publishing whenever
  `CARGO_REGISTRY_TOKEN` is unset, and npm uses it whenever `NPM_TOKEN` is unset.

The npm package is published with provenance either way, and each binary gets a
GitHub build attestation (`gh attestation verify <file> --repo devenjarvis/brine`).
