---
name: release
description: Prepare, verify and publish a versioned release with accurate notes and artifacts.
---

# Release

Use when asked to cut a release, bump the version, or update the changelog.

## Workflow

1. **Confirm scope**: which changes are included since the last tag (`git_log`, `git_diff vX..HEAD`), and whether this is patch, minor or major.
2. **Check release policy**: read the project's release workflow, `RELEASE_VERSION`/version files, packaging scripts and changelog conventions.
3. **Bump versions consistently**: workspace manifest, lockfile, package metadata and any version constants. Run the build so the lockfile updates cleanly.
4. **Update the changelog**: move `Unreleased` entries into a dated version section; group under Added, Changed, Fixed, Security, Removed. Write user-facing notes, not a commit dump.
5. **Verify before tagging**: run the full test suite, linters and a release build. Confirm install scripts and packaging still reference the right names.
6. **Trigger or create the release** using the project's documented mechanism; do not hand-edit generated artifacts.
7. **Verify the published result**: check the tag points at the intended commit, artifacts exist for every supported platform, and checksums/manifests are present.
8. **Report**: release URL/tag, asset summary, version bump files and any known issues.

## Rules

- Do not release with failing tests or uncommitted changes.
- Do not rewrite or move an already published tag unless explicitly asked; prefer a new patch release.
- Never include secrets or environment-specific files in artifacts.
- Keep changelog entries accurate to what shipped; do not claim fixes that are not in the tag.

## Output

List the version, tag/commit, changed files, verification commands and asset status.
