use std::fs::File;
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

use evkbd_core::launch::{Launchers, Program};
use sha2::{Digest, Sha256};

#[derive(Debug)]
pub enum Refusal {
    Unsafe(String),
    Broken(String),
    Missing(String),
    Changed(String),
    Failed(String, io::Error),
}

pub fn private(path: &Path) -> bool {
    let me = unsafe { libc::getuid() };
    let owned = |target: &Path| std::fs::metadata(target).is_ok_and(|meta| meta.uid() == me && meta.mode() & 0o022 == 0);
    owned(path) && path.parent().is_some_and(owned)
}

pub fn load(path: &Path) -> Result<Launchers, Refusal> {
    if !path.exists() {
        return Ok(Launchers::default());
    }
    if !private(path) {
        return Err(Refusal::Unsafe(path.display().to_string()));
    }
    let text = std::fs::read_to_string(path).map_err(|e| Refusal::Failed(path.display().to_string(), e))?;
    Launchers::parse(&text).map_err(|broken| Refusal::Broken(format!("{broken:?}")))
}

pub fn save(path: &Path, launchers: &Launchers) -> io::Result<()> {
    let folder = path.parent().ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    std::fs::create_dir_all(folder)?;
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))?;
    let temporary = path.with_extension("new");
    std::fs::write(&temporary, launchers.render())?;
    std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o600))?;
    std::fs::rename(&temporary, path)
}

pub fn digest(file: &mut File) -> io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 16];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

pub fn executable(path: &Path) -> io::Result<File> {
    let file = File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.mode() & 0o111 == 0 {
        return Err(io::Error::from(io::ErrorKind::PermissionDenied));
    }
    Ok(file)
}

pub fn launch(program: &Program) -> Result<u32, Refusal> {
    let mut file = executable(Path::new(&program.path)).map_err(|_| Refusal::Missing(program.path.clone()))?;
    let hash = digest(&mut file).map_err(|e| Refusal::Failed(program.path.clone(), e))?;
    if hash != program.sha256 {
        return Err(Refusal::Changed(program.path.clone()));
    }
    let descriptor = file.as_raw_fd();
    let mut command = Command::new(format!("/proc/self/fd/{descriptor}"));
    command.arg0(&program.path).args(&program.args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(home) = std::env::var_os("HOME") {
        command.current_dir(home);
    }
    unsafe {
        command.pre_exec(move || {
            if libc::fcntl(descriptor, libc::F_SETFD, 0) < 0 || libc::setsid() < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let child = command.spawn().map_err(|e| Refusal::Failed(program.path.clone(), e))?;
    Ok(child.id())
}
