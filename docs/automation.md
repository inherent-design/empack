# Build pack archives in GitHub Actions

Empack-generated projects include workflows that check authoring changes and build release archives. They operate on the pack's source repository, separately from installed game instances and any signed update host.

## Configure the generated workflows

New projects include validation and release workflows plus `.github/scripts/empack-ci.py`. They build the profiles listed in `build.default` and apply the authored optional defaults.

To choose explicit profiles, set `EMPACK_PROFILES` in both workflows, one name per line. Set `JAVA_VERSION` for the pack's runtime; the generated value is its selected Java preference.

Commit the authoring documents, bindings, and lock together before running CI. A release tag must be `v` followed by the version in `empack.yml`.

The release attaches every selected distribution and `SHA256SUMS`, using normalized download filenames. It does not upload those files to mod providers or configure a signed update host.

Existing workflow files are not automatically upgraded. Review their pinned engine and generated helper together when deliberately adopting another Empack version.

## Customize exports

Managed templates retain their generated preparation and launch integration. Names and unrelated settings remain customizable; changing a managed entry point also has to preserve its supported behavior.

See [consumer configuration](design/builds.md) for Prism settings, [server entry points](servers.md#existing-exports-and-custom-scripts) for script requirements, and [automation templates](design/automation.md#templates) for memory settings. Use the [server guide](servers.md) for Java selection, console/GUI entry points, and EULA handling.

For installation verification, failure handling, and GitHub release assets, continue with [project automation](design/automation.md). Offering signed-channel updates is a separate [publishing workflow](publishing.md).
