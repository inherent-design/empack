"""Deterministic workspace stamping for immutable release build inputs."""
import copy
import hashlib
from pathlib import Path
import re
import subprocess
import tomllib

from .evidence import sha256


def release_version(value):
    number = r"(?:0|[1-9][0-9]*)"
    if not re.fullmatch(rf"{number}\.{number}\.{number}(?:-(?:alpha|beta|rc)(?:\.{number})?)?", value):
        raise ValueError("Expected a release version with an optional alpha, beta or rc suffix")
    return value


def publication_version(value):
    """Keep historical version admission separate from new beta publication."""
    value = release_version(value)
    if re.search(r"-beta(?:\.0)?$", value):
        raise ValueError("New beta releases must start at beta.1 and use a positive sequence number")
    return value


def stamped_sources(root, version, *, source=None):
    version = release_version(version)
    manifest = (root / "Cargo.toml").read_text(encoding="utf-8") if source is None else source["Cargo.toml"]
    lock = (root / "Cargo.lock").read_text(encoding="utf-8") if source is None else source["Cargo.lock"]
    original_manifest = tomllib.loads(manifest)
    original_lock = tomllib.loads(lock)
    workspace = original_manifest["workspace"]
    if workspace["metadata"]["empack"]["release-target"] != version:
        raise ValueError("Release version differs from the reviewed workspace release target")
    names = set()
    for member in workspace["members"]:
        path = (root / member).resolve()
        if not path.is_relative_to(root.resolve()):
            raise ValueError("Workspace member is outside the release source")
        package = tomllib.loads((path / "Cargo.toml").read_text(encoding="utf-8"))["package"]
        if package["version"] != {"workspace": True} or package["name"] in names:
            raise ValueError("Release members must inherit one workspace version and have unique names")
        names.add(package["name"])
    if not names:
        raise ValueError("Release workspace has no packages")
    expected_manifest = copy.deepcopy(original_manifest)
    expected_manifest["workspace"]["package"]["version"] = version
    section = re.search(r"(?ms)^\[workspace\.package\]\s*\n.*?(?=^\[|\Z)", manifest)
    if not section:
        raise ValueError("Workspace package section is missing")
    stamped, count = re.subn(r'(?m)^version[ \t]*=[ \t]*"[^"]*"[ \t]*$',
                            f'version = "{version}"', section[0])
    if count != 1:
        raise ValueError("Workspace version needs a single canonical assignment")
    manifest = manifest[:section.start()] + stamped + manifest[section.end():]

    old = workspace["package"]["version"]
    expected_lock = copy.deepcopy(original_lock)
    selected = set()
    for package in expected_lock["package"]:
        if package["name"] in names:
            if package.get("source") or package["name"] in selected or package["version"] != old:
                raise ValueError("Workspace lock entries are ambiguous or stale")
            selected.add(package["name"])
            package["version"] = version
        # Current workspace dependency identities are unqualified names. Refuse a
        # future ambiguous/version-qualified shape instead of resolving it silently.
        if any(dependency.split(" ")[0] in names and " " in dependency
               for dependency in package.get("dependencies", [])):
            raise ValueError("Version-qualified workspace dependencies need an explicit lock migration")
    if selected != names:
        raise ValueError("Lockfile is missing a workspace package")
    blocks = re.split(r"(?m)(?=^\[\[package\]\]\s*$)", lock)
    for index, block in enumerate(blocks):
        values = tomllib.loads(block).get("package", [])
        if values and values[0]["name"] in names:
            blocks[index], count = re.subn(r'(?m)^version = "[^"]*"$', f'version = "{version}"', block)
            if count != 1:
                raise ValueError("Workspace lock version needs a single canonical assignment")
    lock = "".join(blocks)
    if tomllib.loads(manifest) != expected_manifest or tomllib.loads(lock) != expected_lock:
        raise ValueError("Release stamping changed inputs beyond workspace package versions")
    return {"Cargo.toml": manifest, "Cargo.lock": lock}, sorted(names)


def source_provenance(root, release_inputs=None):
    """Observe dirty paths; admit a release stamp only against the committed source.

    A dirty development observation remains useful component evidence. Supplying
    release inputs instead requires the exact two-file version transformation;
    arbitrary changes never become an expected stamp merely by sharing its paths.
    """
    def git(*args):
        return subprocess.check_output(["git", *args], cwd=root)
    revision = git("rev-parse", "HEAD").decode().strip()
    tree = git("rev-parse", "HEAD^{tree}").decode().strip()
    paths = sorted({path.decode("utf-8") for data in (
        git("diff", "HEAD", "--name-only", "-z"),
        git("ls-files", "--others", "--exclude-standard", "-z"))
        for path in data.split(b"\0") if path})
    result = dict(source_revision=revision, source_tree=tree, changed_paths=paths,
                  classification="development-changes" if paths else "clean")
    if release_inputs is None:
        return result
    record = release_inputs
    if (record.get("schema") != 1 or record.get("kind") != "release-build-inputs"
            or record.get("source_revision") != revision or record.get("source_tree") != tree
            or record.get("build_date") != git("show", "-s", "--format=%cI", revision).decode().strip()
            or set(paths) - {"Cargo.toml", "Cargo.lock"}
            or git("diff", "HEAD", "--summary", "--", "Cargo.toml", "Cargo.lock").strip()
            or any((root / name).is_symlink() or not (root / name).is_file()
                   for name in ("Cargo.toml", "Cargo.lock"))):
        raise ValueError("Consumer source differs from the reviewed release checkout")
    raw = {name: git("show", f"HEAD:{name}") for name in ("Cargo.toml", "Cargo.lock")}
    source = {name: value.decode("utf-8").replace("\r\n", "\n") for name, value in raw.items()}
    stamped, names = stamped_sources(root, record["version"], source=source)
    expected = {name: hashlib.sha256(text.encode("utf-8")).hexdigest() for name, text in stamped.items()}
    # Git's checkout conversion may produce CRLF before the stamp on Windows.
    # Admit only that explicit representation difference, not arbitrary old bytes.
    before = record.get("before", {})
    if (record.get("workspace_packages") != names or record.get("stamped") != expected
            or any(sha256(root / name) != digest for name, digest in expected.items())
            or set(before) != set(source)
            or any(before[name] not in {
                hashlib.sha256(source[name].encode()).hexdigest(),
                hashlib.sha256(source[name].replace("\n", "\r\n").encode()).hexdigest()
            } for name in source)
            or record.get("toolchain_text_sha256") != hashlib.sha256(
                (root / "rust-toolchain.toml").read_text(encoding="utf-8").encode()).hexdigest()):
        raise ValueError("Consumer version stamp changed inputs beyond reviewed workspace versions")
    return dict(result, classification="release-version-stamp", release_version=record["version"],
                stamped=expected)


def prepare(root, version):
    def git(*args):
        return subprocess.check_output(["git", *args], cwd=root, text=True).strip()
    if git("status", "--porcelain", "--untracked-files=normal"):
        raise ValueError("Release preparation requires a clean source checkout")
    revision = git("rev-parse", "HEAD")
    tree = git("rev-parse", "HEAD^{tree}")
    changed, names = stamped_sources(root, version)
    before = {name: sha256(root / name) for name in changed}
    # All admission and semantic comparisons finish before either input is written.
    # This runs in a disposable release checkout; failure never publishes anything.
    for name, text in changed.items():
        (root / name).write_text(text, encoding="utf-8", newline="\n")
    return {"schema": 1, "kind": "release-build-inputs", "source_revision": revision,
            "source_tree": tree, "version": version, "workspace_packages": names,
            "build_date": git("show", "-s", "--format=%cI", revision),
            "before": before, "stamped": {name: sha256(root / name) for name in changed},
            "toolchain_text_sha256": hashlib.sha256(
                (root / "rust-toolchain.toml").read_text(encoding="utf-8").encode("utf-8")).hexdigest(),
            "scope": "workspace version stamping only; locked build and qualification still required"}

