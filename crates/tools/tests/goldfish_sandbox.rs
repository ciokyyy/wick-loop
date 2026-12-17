#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(target_os = "linux")]
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Output};
use std::sync::Arc;

use tools::sandbox::GoldfishSandbox;

fn run(sandbox: &Arc<GoldfishSandbox>, program: &str, args: &[&str]) -> std::io::Result<Output> {
    let mut command = Command::new(program);
    command.args(args);
    let sandbox = Arc::clone(sandbox);
    unsafe {
        command.pre_exec(move || sandbox.restrict_self());
    }
    command.output()
}

#[test]
fn landlock_restricts_a_non_python_child_to_the_executable_and_read_roots() {
    let dir = tempfile::tempdir().expect("tempdir");
    let project = dir.path().join("project");
    let worker = dir.path().join("worker");
    fs::create_dir_all(&project).expect("project");
    fs::create_dir_all(&worker).expect("worker");
    fs::write(project.join("ok.txt"), "allowed\n").expect("ok file");

    let make = || {
        Arc::new(
            GoldfishSandbox::new(
                std::slice::from_ref(&project),
                &worker,
                Path::new("/bin/cat"),
            )
            .expect("sandbox"),
        )
    };

    let ok = run(
        &make(),
        "/bin/cat",
        &[project.join("ok.txt").to_str().unwrap()],
    )
    .expect("spawn /bin/cat");
    assert!(ok.status.success(), "{ok:?}");
    assert_eq!(String::from_utf8_lossy(&ok.stdout), "allowed\n");

    let denied = run(&make(), "/bin/cat", &["/etc/passwd"]).expect("spawn /bin/cat /etc/passwd");
    assert!(!denied.status.success(), "{denied:?}");
    let stderr = String::from_utf8_lossy(&denied.stderr);
    assert!(stderr.contains("Permission denied"), "{stderr}");

    let sh = run(&make(), "/bin/sh", &["-c", "printf hacked"]).expect_err("execve /bin/sh");
    assert_eq!(sh.kind(), std::io::ErrorKind::PermissionDenied, "{sh}");
    assert_eq!(sh.raw_os_error(), Some(libc::EACCES), "{sh}");
}
