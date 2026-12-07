# Build pack archives in GitHub Actions

Empack-generated projects include workflows for checking authoring changes and building release archives. These workflows operate on the pack's source repository. They do not update personal game instances or configure a signed update host.

## Configure the generated workflows

New projects include validation and release workflows plus `.github/scripts/empack-ci.py`. They build the profiles in `build.default`. Set `EMPACK_PROFILES` in both workflows to select explicit names, one per line. Both workflows apply authored optional defaults. Set `JAVA_VERSION` for your runtime; the generated value is the selected Java preference.

Commit coherent authoring documents, bindings and lock before running CI. A release tag must be `v` followed by the version in `empack.yml`. The release attaches every selected distribution and `SHA256SUMS`, using normalized download filenames. It does not upload to provider platforms. Existing workflow files are not automatically upgraded.

Managed templates retain generated preparation and launch integration. See [consumer configuration](design/builds.md) for the supported Prism grammar, [server entry points](servers.md#existing-exports-and-custom-scripts) for script requirements and [automation templates](design/automation.md#templates) for memory settings. Unrelated names and settings remain customizable.

See [project automation](design/automation.md) for installation verification, failure handling and GitHub release assets. Native signed-channel deployment remains a separate [publishing workflow](publishing.md).

Server exports start without the Minecraft GUI through `start.sh` or `start.bat`. Use `start_gui.sh` or `start_gui.bat` to request the GUI. See [running a server](servers.md) for Java, installation, EULA handling and Windows errors.
