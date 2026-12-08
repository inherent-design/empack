//! Opt-in native fixtures own only disposable images, never caller-selected volumes.
use anyhow::{Context, Result, ensure};
use assert_cmd::Command;
use serde_json::Value;
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[cfg(test)]
const DETACH_ATTEMPTS: usize = 5;
// Ordinary remount and final cleanup allow Disk Arbitration to settle after an unmount.
// Keep this separate from the short operation/exhaustion contract below.
const CLEANUP_DETACH_ATTEMPTS: usize = 10;

#[derive(Debug)]
struct CommandFailure {
    program: String,
    arguments: Vec<std::ffi::OsString>,
    status: std::process::ExitStatus,
    stdout: String,
    stderr: String,
}
impl std::fmt::Display for CommandFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} {:?} failed ({}):\nstdout:\n{}\nstderr:\n{}",
            self.program, self.arguments, self.status, self.stdout, self.stderr
        )
    }
}
impl std::error::Error for CommandFailure {}

fn diagnostic(bytes: &[u8]) -> String {
    let limit = bytes.len().min(32 * 1024);
    let mut text = String::from_utf8_lossy(&bytes[..limit]).into_owned();
    if limit < bytes.len() {
        text.push_str("\n[native tool diagnostic truncated]\n");
    }
    text
}

fn is_busy(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<CommandFailure>()
        .is_some_and(|failure| {
            failure.program == "/usr/bin/hdiutil"
                && failure.status.code().is_some_and(|code| {
                    std::io::Error::from_raw_os_error(code).kind()
                        == std::io::ErrorKind::ResourceBusy
                })
        })
}

fn run(program: &str, args: &[&std::ffi::OsStr], input: Option<Vec<u8>>) -> Result<Vec<u8>> {
    let mut command = Command::new(program);
    command.args(args).timeout(Duration::from_secs(90));
    if let Some(bytes) = input {
        command.write_stdin(bytes);
    }
    let output = command
        .output()
        .with_context(|| format!("Cannot execute native fixture command {program} {args:?}"))?;
    if !output.status.success() {
        return Err(CommandFailure {
            program: program.into(),
            arguments: args.iter().map(|arg| (*arg).to_owned()).collect(),
            status: output.status,
            stdout: diagnostic(&output.stdout),
            stderr: diagnostic(&output.stderr),
        }
        .into());
    }
    ensure!(
        output.stdout.len() <= 1 << 20,
        "Native volume metadata exceeds fixture limit"
    );
    Ok(output.stdout)
}

fn plist(program: &str, args: &[&std::ffi::OsStr]) -> Result<Value> {
    let bytes = run(program, args, None)?;
    let json = run(
        "/usr/bin/plutil",
        &[
            "-convert".as_ref(),
            "json".as_ref(),
            "-o".as_ref(),
            "-".as_ref(),
            "-".as_ref(),
        ],
        Some(bytes),
    )?;
    Ok(serde_json::from_slice(&json)?)
}

pub struct ApfsFixture {
    directory: Option<tempfile::TempDir>,
    mount: PathBuf,
    blocker_mount: PathBuf,
    images: [PathBuf; 2],
    finished: bool,
}

impl ApfsFixture {
    pub fn new() -> Result<Self> {
        let directory = tempfile::Builder::new()
            .prefix("empack-apfs-verification-")
            .tempdir()?;
        let root = directory.path().canonicalize()?;
        let fixture = Self {
            directory: Some(directory),
            mount: root.join("volume"),
            blocker_mount: root.join("blocker"),
            images: [
                root.join("subject.sparseimage"),
                root.join("blocker.sparseimage"),
            ],
            finished: false,
        };
        fs::create_dir(&fixture.mount)?;
        fs::create_dir(&fixture.blocker_mount)?;
        for image in &fixture.images {
            run(
                "/usr/bin/hdiutil",
                &[
                    "create".as_ref(),
                    "-size".as_ref(),
                    "128m".as_ref(),
                    "-fs".as_ref(),
                    "APFS".as_ref(),
                    "-type".as_ref(),
                    "SPARSE".as_ref(),
                    "-volname".as_ref(),
                    "EmpackVerification".as_ref(),
                    image.as_os_str(),
                ],
                None,
            )?;
        }
        fixture.attach(0, &fixture.mount)?;
        Ok(fixture)
    }

    pub fn root(&self) -> &Path {
        &self.mount
    }

    fn attach(&self, image: usize, mount: &Path) -> Result<()> {
        run(
            "/usr/bin/hdiutil",
            &[
                "attach".as_ref(),
                "-nobrowse".as_ref(),
                "-noautoopen".as_ref(),
                "-mountpoint".as_ref(),
                mount.as_os_str(),
                self.images[image].as_os_str(),
            ],
            None,
        )?;
        ensure!(
            self.owned()?
                .iter()
                .any(|(path, _)| path == &self.images[image]),
            "Image attachment was not observed"
        );
        Ok(())
    }

    // Requery ownership before detaching. A cached device number is never authority
    // to detach a disk that may since have been assigned to another image.
    fn owned(&self) -> Result<Vec<(PathBuf, String)>> {
        let info = plist("/usr/bin/hdiutil", &["info".as_ref(), "-plist".as_ref()])?;
        let mut result = Vec::new();
        for image in info["images"]
            .as_array()
            .context("Missing native image inventory")?
        {
            let Some(path) = image["image-path"].as_str().map(PathBuf::from) else {
                continue;
            };
            if !self.images.contains(&path) {
                continue;
            }
            let device = image["system-entities"]
                .as_array()
                .and_then(|rows| rows.iter().find_map(|row| row["dev-entry"].as_str()))
                .context("Owned image lacks a device")?;
            ensure!(
                device.starts_with("/dev/disk"),
                "Unexpected native image device"
            );
            result.push((path, device.into()));
        }
        Ok(result)
    }

    fn detach(&self, image: usize) -> Result<()> {
        self.detach_with_attempts(image, CLEANUP_DETACH_ATTEMPTS, || Ok(()))
    }

    #[cfg(test)]
    fn detach_with_busy(&self, image: usize, on_busy: impl FnMut() -> Result<()>) -> Result<()> {
        self.detach_with_attempts(image, DETACH_ATTEMPTS, on_busy)
    }

    fn detach_with_attempts(
        &self,
        image: usize,
        attempts: usize,
        mut on_busy: impl FnMut() -> Result<()>,
    ) -> Result<()> {
        let started = Instant::now();
        for attempt in 1..=attempts {
            // Every request is authorized by a fresh backing-to-device mapping.
            // A device returned by a failed attempt is never reused as authority.
            let Some((_, device)) = self
                .owned()?
                .into_iter()
                .find(|(path, _)| path == &self.images[image])
            else {
                // Retirement is the postcondition. An earlier busy status
                // cannot invalidate a fresh observation of this exact backing.
                if attempt > 1 {
                    eprintln!(
                        "Owned APFS backing {} observed retired after {} requests in {:?}",
                        self.images[image].display(),
                        attempt - 1,
                        started.elapsed()
                    );
                }
                return Ok(());
            };
            let mut arguments = vec!["detach".as_ref(), "-verbose".as_ref()];
            if attempt == attempts {
                // lsof cannot explain a kernel/Disk Arbitration refusal after
                // unmount. Retain the native trace on the last owned request.
                arguments.push("-debug".as_ref());
            }
            arguments.push(device.as_ref());
            match run("/usr/bin/hdiutil", &arguments, None) {
                Ok(_) => {
                    ensure!(
                        !self
                            .owned()?
                            .iter()
                            .any(|(path, _)| path == &self.images[image]),
                        "Owned image remains attached"
                    );
                    if attempt > 1 {
                        eprintln!(
                            "Owned APFS backing {} retired after {attempt} requests in {:?}",
                            self.images[image].display(),
                            started.elapsed()
                        );
                    }
                    return Ok(());
                }
                Err(error) => {
                    if !self
                        .owned()?
                        .iter()
                        .any(|(path, _)| path == &self.images[image])
                    {
                        eprintln!(
                            "Owned APFS backing {} observed retired after failed request {attempt} in {:?}: {error:#}",
                            self.images[image].display(),
                            started.elapsed()
                        );
                        return Ok(());
                    }
                    if attempt == 1 || attempt == attempts || !is_busy(&error) {
                        self.report_open_files(image);
                    }
                    if !is_busy(&error) || attempt == attempts {
                        return Err(error).with_context(|| {
                            format!(
                                "Owned image detach failed after {attempt} attempts in {:?}",
                                started.elapsed()
                            )
                        });
                    }
                    eprintln!(
                        "Owned APFS backing busy on detach attempt {attempt} after {:?}; rechecking ownership before retry",
                        started.elapsed()
                    );
                    on_busy()?;
                    // Unmount completion need not make the backing immediately
                    // ejectable. Space ownership-checked requests without an
                    // exponentially growing delay in the final cleanup budget.
                    std::thread::sleep(Duration::from_millis(200 << (attempt - 1).min(3)));
                }
            }
        }
        unreachable!("the final detach attempt returns its failure")
    }

    fn report_open_files(&self, image: usize) {
        let mount = if image == 0 {
            &self.mount
        } else {
            &self.blocker_mount
        };
        // Never let lsof's filesystem selection fall back to the host filesystem
        // after an unmount. Confirm this mount belongs to the exact owned backing.
        let info = match plist("/usr/bin/hdiutil", &["info".as_ref(), "-plist".as_ref()]) {
            Ok(info) => info,
            Err(error) => {
                eprintln!("Owned image diagnostics unavailable: {error:#}");
                return;
            }
        };
        let owned = info["images"].as_array().and_then(|images| {
            images.iter().find(|row| {
                row["image-path"]
                    .as_str()
                    .is_some_and(|path| Path::new(path) == self.images[image].as_path())
            })
        });
        let Some(owned) = owned else {
            eprintln!("Owned image is no longer attached; open-file diagnostic skipped");
            return;
        };
        let mounted = owned["system-entities"].as_array().is_some_and(|entities| {
            entities.iter().any(|entity| {
                entity["mount-point"]
                    .as_str()
                    .is_some_and(|path| Path::new(path) == mount.as_path())
            })
        });
        let mut command = Command::new("/usr/sbin/lsof");
        command.arg("-Fpcn");
        let selection = if mounted {
            command.args(["+f", "--"]).arg(mount);
            "mount"
        } else {
            eprintln!(
                "Owned image lacks the expected mount; current entities: {}",
                owned["system-entities"]
                    .to_string()
                    .chars()
                    .take(8192)
                    .collect::<String>()
            );
            // The filesystem can already be unmounted while image detachment
            // remains busy. Query this backing and its freshly observed device
            // nodes to distinguish image-helper and raw-device holders, without
            // selecting the host filesystem containing the mount directory.
            command.arg("--").arg(&self.images[image]);
            if let Some(entities) = owned["system-entities"].as_array() {
                for device in entities
                    .iter()
                    .filter_map(|entity| entity["dev-entry"].as_str())
                    .filter(|device| device.starts_with("/dev/disk"))
                {
                    command.arg(device);
                }
            }
            "backing/device"
        };
        let output = command.timeout(Duration::from_secs(5)).output();
        match output {
            Ok(output) => eprintln!(
                "Owned {selection} open-file diagnostic ({}):\n{}\n{}",
                output.status,
                String::from_utf8_lossy(&output.stdout[..output.stdout.len().min(32 * 1024)]),
                String::from_utf8_lossy(&output.stderr[..output.stderr.len().min(32 * 1024)])
            ),
            Err(error) => eprintln!("Owned mount open-file diagnostic unavailable: {error}"),
        }
    }

    fn uuid(&self) -> Result<String> {
        let info = plist(
            "/usr/sbin/diskutil",
            &["info".as_ref(), "-plist".as_ref(), self.mount.as_os_str()],
        )?;
        Ok(info["VolumeUUID"]
            .as_str()
            .context("APFS volume UUID unavailable")?
            .to_owned())
    }

    /// Force real device reassignment while keeping volume, inode and birth identity.
    pub fn remount(&self) -> Result<()> {
        let before = fs::metadata(&self.mount)?;
        let uuid = self.uuid()?;
        if self
            .owned()?
            .iter()
            .any(|(path, _)| path == &self.images[1])
        {
            // Release the earlier device before the subject, so the subject
            // can take it on the next remount without allocating more images.
            self.detach(1)?;
            self.detach(0)?;
        } else {
            self.detach(0)?;
            self.attach(1, &self.blocker_mount)?;
        }
        self.attach(0, &self.mount)?;
        let after = fs::metadata(&self.mount)?;
        ensure!(
            before.dev() != after.dev(),
            "Experiment did not reassign the device number"
        );
        ensure!(
            before.ino() == after.ino()
                && before.created()? == after.created()?
                && uuid == self.uuid()?,
            "Remount changed persistent root identity"
        );
        eprintln!(
            "APFS remount: device {} -> {}; inode {} and volume {} retained",
            before.dev(),
            after.dev(),
            before.ino(),
            uuid
        );
        Ok(())
    }

    fn cleanup(&self) -> Result<()> {
        let mut failures = Vec::new();
        for image in (0..self.images.len()).rev() {
            if self
                .owned()?
                .iter()
                .any(|(path, _)| path == &self.images[image])
                && let Err(error) =
                    self.detach_with_attempts(image, CLEANUP_DETACH_ATTEMPTS, || Ok(()))
            {
                failures.push(format!("{error:#}"));
            }
        }
        if self.owned()?.is_empty() {
            if !failures.is_empty() {
                eprintln!(
                    "Fixture images retired after earlier cleanup failures: {}",
                    failures.join("; ")
                );
            }
            Ok(())
        } else {
            anyhow::bail!(
                "Fixture images remain attached; cleanup failures: {}",
                failures.join("; ")
            )
        }
    }

    fn preserve(&mut self) {
        if let Some(directory) = self.directory.take() {
            eprintln!(
                "Native fixture retained after cleanup failure: {}",
                directory.keep().display()
            );
        }
    }

    pub fn finish(mut self) -> Result<()> {
        let result = self.cleanup();
        if result.is_err() {
            self.preserve();
        }
        self.finished = true;
        result
    }
}

impl Drop for ApfsFixture {
    fn drop(&mut self) {
        if !self.finished
            && let Err(error) = self.cleanup()
        {
            eprintln!("Native fixture cleanup failed: {error:#}");
            self.preserve();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::AsRawFd;
    use std::os::unix::process::ExitStatusExt;

    #[test]
    fn busy_detach_requires_the_owned_tool_and_os_status() {
        for (program, code, message, expected) in [
            ("/usr/bin/hdiutil", 16, "localized diagnostic", true),
            ("/usr/bin/hdiutil", 1, "Resource busy", false),
            ("/other/program", 16, "Resource busy", false),
        ] {
            let error = anyhow::Error::new(CommandFailure {
                program: program.into(),
                arguments: vec!["detach".into(), "/dev/disk-owned-fixture".into()],
                status: std::process::ExitStatus::from_raw(code << 8),
                stdout: "native progress".into(),
                stderr: message.into(),
            });
            assert_eq!(is_busy(&error), expected);
        }
        assert!(!is_busy(&anyhow::anyhow!("Resource busy")));
    }

    #[test]
    fn native_command_failure_preserves_bounded_stdout_and_stderr() {
        let error = run(
            "/bin/sh",
            &[
                "-c".as_ref(),
                "printf 'native progress'; printf 'native failure' >&2; exit 16".as_ref(),
            ],
            None,
        )
        .unwrap_err();
        let failure = error.downcast_ref::<CommandFailure>().unwrap();
        assert_eq!(failure.status.code(), Some(16));
        assert_eq!(failure.stdout, "native progress");
        assert_eq!(failure.stderr, "native failure");
        assert_eq!(
            format!("{error:#}"),
            "/bin/sh [\"-c\", \"printf 'native progress'; printf 'native failure' >&2; exit 16\"] failed (exit status: 16):\nstdout:\nnative progress\nstderr:\nnative failure"
        );
        assert!(!is_busy(&error), "an unrelated command grants no retry");
        let mut oversized = vec![b'x'; 32 * 1024];
        oversized.extend_from_slice(b"not retained");
        assert_eq!(
            diagnostic(&oversized),
            format!(
                "{}\n[native tool diagnostic truncated]\n",
                "x".repeat(32 * 1024)
            )
        );
        assert_eq!(diagnostic(b"\xff"), "\u{fffd}");
    }

    #[test]
    #[ignore = "opt-in native APFS images; exercises real busy handles and device reassignment"]
    fn native_image_cleanup_rechecks_ownership_after_busy_and_bounds_retirement() -> Result<()> {
        let volume = ApfsFixture::new()?;
        let mut held = Some(fs::File::create(volume.root().join("held-by-fixture.txt"))?);
        let mut reassigned = false;
        volume.detach_with_busy(0, || {
            if !reassigned {
                drop(held.take());
                // Reassign the old device to the blocker before the retry. A
                // cached device would detach the wrong backing or leave ours live.
                volume.remount()?;
                reassigned = true;
            }
            Ok(())
        })?;
        assert!(reassigned, "the real held file must have blocked detach");
        let owned = volume.owned()?;
        assert!(!owned.iter().any(|(path, _)| path == &volume.images[0]));
        assert!(owned.iter().any(|(path, _)| path == &volume.images[1]));

        volume.attach(0, &volume.mount)?;
        let mut held = Some(fs::File::create(
            volume.root().join("retired-after-busy.txt"),
        )?);
        let mut retired_after_busy = 0;
        volume.detach_with_busy(0, || {
            retired_after_busy += 1;
            drop(held.take());
            // The earlier request failed, but the exact owned backing can
            // retire before its next retry. Fresh absence must win over that
            // earlier status, without touching the blocker or deleting bytes.
            volume.detach(0)
        })?;
        assert_eq!(retired_after_busy, 1);
        let owned = volume.owned()?;
        assert!(!owned.iter().any(|(path, _)| path == &volume.images[0]));
        assert!(owned.iter().any(|(path, _)| path == &volume.images[1]));
        assert!(volume.images[0].is_file());
        volume.detach(0)?;
        assert!(volume.images[0].is_file());

        volume.attach(0, &volume.mount)?;
        let held = fs::File::create(volume.root().join("held-until-failure.txt"))?;
        let held_descriptor = held.as_raw_fd();
        let held_identity = held.metadata()?;
        let mut still_busy = 0;
        let error = volume
            .detach_with_busy(0, || {
                still_busy += 1;
                Ok(())
            })
            .unwrap_err();
        assert!(is_busy(&error), "{error:#}");
        assert_eq!(still_busy, DETACH_ATTEMPTS - 1);
        assert!(
            volume.images[0].is_file(),
            "failed retirement discarded its backing"
        );
        assert!(
            volume
                .owned()?
                .iter()
                .any(|(path, _)| path == &volume.images[0])
        );
        drop(held);
        // A numeric descriptor can be reused after drop. Record its current
        // device/inode in this process without selecting the host filesystem
        // or interpreting the diagnostic as detach authority.
        let pid = std::process::id().to_string();
        let descriptor = held_descriptor.to_string();
        let observation = match run(
            "/usr/sbin/lsof",
            &[
                "-nP".as_ref(),
                "-a".as_ref(),
                "-p".as_ref(),
                pid.as_ref(),
                "-d".as_ref(),
                descriptor.as_ref(),
                "-FpfDti".as_ref(),
            ],
            None,
        ) {
            Ok(bytes) => diagnostic(&bytes),
            Err(error) => format!("{error:#}"),
        };
        eprintln!(
            "After dropping fixture reader: pid {pid}, descriptor {descriptor}, expected device {:#x}, inode {}; descriptor-only observation:\n{observation}",
            held_identity.dev(),
            held_identity.ino()
        );
        volume.finish()?;

        // Final fixture retirement can outlast the short operation retry
        // budget, just as Disk Arbitration can remain busy after unmount.
        // Keep a real holder through that budget, then release it cooperatively.
        // Its deliberate hold must not consume the cleanup allowance: after
        // release, permit the same settlement requests as ordinary cleanup.
        let volume = ApfsFixture::new()?;
        let mut held = Some(fs::File::create(
            volume.root().join("delayed-retirement.txt"),
        )?);
        let mut busy = 0;
        volume.detach_with_attempts(0, DETACH_ATTEMPTS + CLEANUP_DETACH_ATTEMPTS, || {
            busy += 1;
            if busy == DETACH_ATTEMPTS {
                drop(held.take());
            }
            Ok(())
        })?;
        assert!(busy >= DETACH_ATTEMPTS);
        assert!(held.is_none());
        assert!(
            !volume
                .owned()?
                .iter()
                .any(|(path, _)| path == &volume.images[0])
        );
        volume.finish()
    }
}
