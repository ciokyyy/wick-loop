use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[cfg(target_os = "linux")]
use std::sync::Mutex;

#[cfg(target_os = "linux")]
use landlock::{
    Access, AccessFs, AccessNet, LandlockStatus, PathBeneath, PathFd, Ruleset, RulesetAttr,
    RulesetCreated, RulesetCreatedAttr, RulesetStatus, ABI,
};

pub const GOLDFISH_AUDIT_HOOK_PY: &str = r#"import ctypes as _wick_ctypes, socket as _wick_socket, threading as _wick_threading
_WICK_READ_ROOTS = __WICK_READ_ROOTS__
_WICK_WORKER = __WICK_WORKER__
_WICK_SOCKET = __WICK_SOCKET__
_WICK_PSEUDO_FILES = ("/dev/null", "/dev/urandom")
_WICK_LOCAL = _wick_threading.local()

def _wick_under(path, roots):
    for root in roots:
        if path == root:
            return True
        prefix = root.rstrip("/") + "/"
        if path.startswith(prefix):
            return True
    return False

def _wick_resolve(path):
    if path is None:
        path = os.getcwd()
    elif isinstance(path, int):
        try:
            path = os.readlink("/proc/self/fd/%d" % path)
        except Exception as exc:
            raise PermissionError("goldfish sandbox: file descriptor access is not allowed") from exc
    try:
        text = os.fsdecode(path)
    except Exception as exc:
        raise PermissionError("goldfish sandbox: invalid path") from exc
    if not os.path.isabs(text):
        text = os.path.join(os.getcwd(), text)
    try:
        return os.path.realpath(text)
    except Exception as exc:
        raise PermissionError("goldfish sandbox: cannot resolve path") from exc

def _wick_mut(paths):
    for path in paths:
        resolved = _wick_resolve(path)
        if not _wick_under(resolved, [_WICK_WORKER]):
            raise PermissionError("goldfish sandbox: filesystem change outside the worker directory")

def _wick_check_open(args):
    path = args[0] if args else None
    mode = args[1] if len(args) > 1 else None
    flags = args[2] if len(args) > 2 else 0
    resolved = _wick_resolve(path)
    writing = isinstance(mode, str) and any(ch in mode for ch in "wax+")
    if isinstance(mode, int) and mode & (os.O_WRONLY | os.O_RDWR | os.O_CREAT | os.O_TRUNC | os.O_APPEND):
        writing = True
    if isinstance(flags, int) and flags & (os.O_WRONLY | os.O_RDWR | os.O_CREAT | os.O_TRUNC | os.O_APPEND):
        writing = True
    if writing:
        if not (_wick_under(resolved, [_WICK_WORKER]) or resolved in _WICK_PSEUDO_FILES):
            raise PermissionError("goldfish sandbox: write outside the worker directory")
    elif not (_wick_under(resolved, _WICK_READ_ROOTS) or resolved in _WICK_PSEUDO_FILES):
        raise PermissionError("goldfish sandbox: read outside the allowed roots")

def _wick_audit(event, args):
    if getattr(_WICK_LOCAL, "busy", False):
        return
    _WICK_LOCAL.busy = True
    try:
        if event == "open":
            _wick_check_open(args)
        elif event in ("os.listdir", "os.scandir"):
            if not args:
                raise PermissionError("goldfish sandbox: directory listing outside the allowed roots")
            resolved = _wick_resolve(args[0])
            if not _wick_under(resolved, _WICK_READ_ROOTS):
                raise PermissionError("goldfish sandbox: directory listing outside the allowed roots")
        elif event in ("os.remove", "os.unlink", "os.mkdir", "os.rmdir", "os.chmod", "os.lchmod",
                       "os.chown", "os.lchown", "os.truncate", "os.utime", "os.mkfifo", "os.mknod",
                       "shutil.rmtree", "os.removexattr", "os.setxattr"):
            if args:
                _wick_mut([args[0]])
        elif event in ("os.rename", "os.replace", "os.link"):
            _wick_mut([args[0], args[1]])
        elif event == "os.symlink":
            _wick_mut([args[1]])
        elif (event in ("subprocess.Popen", "os.system", "os.posix_spawn", "os.spawn", "os.fork",
                        "os.forkpty") or event.startswith("os.exec") or event.startswith("os.spawn")):
            raise PermissionError("goldfish sandbox: processes are denied")
        elif event == "socket.connect":
            sock = args[0] if args else None
            addr = args[1] if len(args) > 1 else None
            raw = None
            if isinstance(addr, (str, bytes)):
                raw = os.fsdecode(addr)
            try:
                if getattr(sock, "family", None) == _wick_socket.AF_UNIX and raw == _WICK_SOCKET:
                    return
            except Exception:
                pass
            raise PermissionError("goldfish sandbox: network access is denied")
        elif event in ("socket.bind", "socket.sendto", "socket.sendmsg", "socket.getaddrinfo",
                       "socket.gethostbyname", "socket.gethostbyname_ex", "socket.gethostbyaddr",
                       "socket.getnameinfo", "socket.getservbyname", "socket.getservbyport"):
            raise PermissionError("goldfish sandbox: network access is denied")
        elif event.startswith("ctypes.dlopen") or event.startswith("ctypes.dlsym"):
            raise PermissionError("goldfish sandbox: dynamic library loading is denied")
    finally:
        _WICK_LOCAL.busy = False

sys.addaudithook(_wick_audit)
"#;

pub struct GoldfishSandbox {
    read_roots: Vec<String>,
    worker_dir: String,
    #[cfg(target_os = "linux")]
    ruleset: Mutex<Option<RulesetCreated>>,
}

impl GoldfishSandbox {
    pub fn new(read_roots: &[PathBuf], worker_dir: &Path, executable: &Path) -> io::Result<Self> {
        let worker = std::fs::canonicalize(worker_dir)?;
        let executable = std::fs::canonicalize(executable)?;
        let mut read_paths = Vec::new();
        let mut runtime_read_paths = Vec::new();
        for root in read_roots {
            push_path(&mut read_paths, root);
        }
        for dir in ["/lib", "/lib64", "/usr/lib", "/usr/lib64"] {
            push_path(&mut read_paths, Path::new(dir));
            push_path(&mut runtime_read_paths, Path::new(dir));
        }
        let runtime = runtime_paths().map_err(io::Error::other)?;
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .and_then(|path| std::fs::canonicalize(path).ok());
        for path in runtime {
            let canonical = std::fs::canonicalize(&path).unwrap_or(path);
            if canonical == Path::new("/")
                || canonical == Path::new("/usr")
                || home.as_ref().is_some_and(|home| canonical == *home)
            {
                continue;
            }
            push_path(&mut read_paths, &canonical);
            push_path(&mut runtime_read_paths, &canonical);
        }
        for entry in ["/etc/ld.so.cache", "/etc/localtime", "/etc/ssl/certs"] {
            push_path(&mut read_paths, Path::new(entry));
        }
        let pseudo_files: Vec<PathBuf> = ["/dev/null", "/dev/urandom"]
            .into_iter()
            .filter_map(|path| std::fs::canonicalize(path).ok())
            .collect();

        let mut hook_roots = read_paths
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        hook_roots.push(worker.to_string_lossy().into_owned());
        for path in &pseudo_files {
            hook_roots.push(path.to_string_lossy().into_owned());
        }
        hook_roots.sort();
        hook_roots.dedup();

        #[cfg(target_os = "linux")]
        let ruleset = build_ruleset(
            &read_paths,
            &runtime_read_paths,
            &pseudo_files,
            &worker,
            &executable,
        )?;

        Ok(Self {
            read_roots: hook_roots,
            worker_dir: worker.to_string_lossy().into_owned(),
            #[cfg(target_os = "linux")]
            ruleset: Mutex::new(Some(ruleset)),
        })
    }

    pub fn restrict_self(&self) -> io::Result<()> {
        #[cfg(target_os = "linux")]
        {
            let ruleset = self
                .ruleset
                .lock()
                .map_err(|_| io::Error::other("landlock ruleset lock poisoned"))?
                .take()
                .ok_or_else(|| io::Error::other("landlock ruleset already applied"))?;
            let status = ruleset.restrict_self().map_err(io::Error::other)?;
            match status.ruleset {
                RulesetStatus::FullyEnforced => Ok(()),
                RulesetStatus::PartiallyEnforced if old_abi(&status.landlock) => Ok(()),
                RulesetStatus::PartiallyEnforced | RulesetStatus::NotEnforced => Err(
                    io::Error::other(format!("landlock not fully enforced: {:?}", status.ruleset)),
                ),
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = self;
            Ok(())
        }
    }

    pub fn audit_hook(&self, socket_path: &Path) -> String {
        let roots = serde_json::to_string(&self.read_roots).unwrap_or_else(|_| "[]".to_string());
        let worker = serde_json::to_string(&self.worker_dir).unwrap_or_else(|_| "\"\"".to_string());
        let socket = serde_json::to_string(&socket_path.to_string_lossy())
            .unwrap_or_else(|_| "\"\"".to_string());
        GOLDFISH_AUDIT_HOOK_PY
            .replace("__WICK_READ_ROOTS__", &roots)
            .replace("__WICK_WORKER__", &worker)
            .replace("__WICK_SOCKET__", &socket)
    }
}

fn push_path(paths: &mut Vec<PathBuf>, path: &Path) {
    if let Ok(path) = std::fs::canonicalize(path) {
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
}

pub fn resolve_python() -> io::Result<PathBuf> {
    let configured = std::env::var_os("WICK_EL_PYTHON")
        .filter(|value| !value.to_string_lossy().trim().is_empty())
        .unwrap_or_else(|| "python3".into());
    let path = PathBuf::from(&configured);
    if path.is_absolute() || path.components().count() > 1 {
        return std::fs::canonicalize(&path);
    }
    let search = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&search) {
        let candidate = dir.join(&path);
        if candidate.is_file() {
            return std::fs::canonicalize(&candidate);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!("python interpreter not found: {}", path.display()),
    ))
}

fn runtime_paths() -> Result<Vec<PathBuf>, String> {
    static RUNTIME: OnceLock<Result<Vec<PathBuf>, String>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            let python = resolve_python().map_err(|err| err.to_string())?;
            let script = "import json, sysconfig; d = sysconfig.get_paths(); print(json.dumps([d.get(k, '') for k in ('stdlib', 'platstdlib', 'purelib', 'platlib')]))";
            let output = std::process::Command::new(&python)
                .args(["-I", "-c", script])
                .output()
                .map_err(|err| format!("sysconfig probe: {err}"))?;
            if !output.status.success() {
                return Err(format!(
                    "sysconfig probe failed: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ));
            }
            let values: Vec<String> = serde_json::from_slice(&output.stdout)
                .map_err(|err| format!("sysconfig probe output: {err}"))?;
            Ok(values
                .into_iter()
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .collect())
        })
        .clone()
}

#[cfg(target_os = "linux")]
fn build_ruleset(
    read_paths: &[PathBuf],
    runtime_read_paths: &[PathBuf],
    pseudo_files: &[PathBuf],
    worker: &Path,
    executable: &Path,
) -> io::Result<RulesetCreated> {
    let mut ruleset = Ruleset::default()
        .handle_access(AccessFs::from_all(ABI::V4))
        .map_err(io::Error::other)?
        .handle_access(AccessNet::from_all(ABI::V4))
        .map_err(io::Error::other)?
        .create()
        .map_err(io::Error::other)?;

    let read_only_dir = AccessFs::ReadFile | AccessFs::ReadDir;
    ruleset = ruleset
        .add_rule(PathBeneath::new(
            PathFd::new(executable).map_err(io::Error::other)?,
            AccessFs::ReadFile | AccessFs::Execute,
        ))
        .map_err(io::Error::other)?;
    for path in read_paths {
        if path == executable {
            continue;
        }
        let is_dir = std::fs::metadata(path)
            .map(|meta| meta.is_dir())
            .unwrap_or(false);
        let access = if !is_dir {
            AccessFs::ReadFile.into()
        } else if runtime_read_paths.contains(path) {
            AccessFs::from_read(ABI::V4)
        } else {
            read_only_dir
        };
        ruleset = ruleset
            .add_rule(PathBeneath::new(
                PathFd::new(path).map_err(io::Error::other)?,
                access,
            ))
            .map_err(io::Error::other)?;
    }
    ruleset = ruleset
        .add_rule(PathBeneath::new(
            PathFd::new(worker).map_err(io::Error::other)?,
            AccessFs::from_all(ABI::V4),
        ))
        .map_err(io::Error::other)?;
    for path in pseudo_files {
        ruleset = ruleset
            .add_rule(PathBeneath::new(
                PathFd::new(path).map_err(io::Error::other)?,
                AccessFs::ReadFile | AccessFs::WriteFile,
            ))
            .map_err(io::Error::other)?;
    }
    Ok(ruleset)
}

#[cfg(target_os = "linux")]
fn old_abi(landlock: &LandlockStatus) -> bool {
    matches!(
        landlock,
        LandlockStatus::Available { effective_abi, .. } if *effective_abi < ABI::V4
    )
}
