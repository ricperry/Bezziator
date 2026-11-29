// SPDX-License-Identifier: GPL-3.0-or-later
//! Bounded local Linux IO. Publication outcomes are distinct from durability.
use bezziator_svg::SvgDocument;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    ffi::CString,
    fmt,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    },
    path::{Component, Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Io,
    Conflict,
    Unsupported,
    Cancelled,
}
#[derive(Clone, Debug)]
pub struct Error {
    pub kind: Kind,
    pub message: String,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self {
            kind: Kind::Io,
            message: e.to_string(),
        }
    }
}
fn fail(kind: Kind, message: impl Into<String>) -> Error {
    Error {
        kind,
        message: message.into(),
    }
}
pub type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fingerprint {
    dev: u64,
    ino: u64,
    size: u64,
    mode: u32,
    uid: u32,
    gid: u32,
    links: u64,
    modified: (i64, i64),
    changed: (i64, i64),
    hash: [u8; 32],
    attrs: BTreeMap<Vec<u8>, Vec<u8>>,
}
#[derive(Clone, Debug)]
pub struct Binding {
    pub path: PathBuf,
    pub expected: Option<Fingerprint>,
}
pub struct Opened {
    pub document: SvgDocument,
    pub binding: Binding,
}
#[derive(Debug)]
pub struct Published {
    pub binding: Option<Binding>,
    pub uncertainty: Option<String>,
}
#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);
impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed)
    }
    fn check(&self) -> Result<()> {
        if self.0.load(Ordering::Relaxed) {
            Err(fail(
                Kind::Cancelled,
                "File operation canceled before publication",
            ))
        } else {
            Ok(())
        }
    }
}
/// Reject symlink components and parent traversal; native choosers supply absolute routes.
pub fn route(path: &Path) -> Result<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut out = PathBuf::new();
    let components: Vec<_> = absolute.components().collect();
    for (i, c) in components.iter().enumerate() {
        match c {
            Component::RootDir | Component::Normal(_) => out.push(c.as_os_str()),
            Component::CurDir => continue,
            _ => {
                return Err(fail(
                    Kind::Unsupported,
                    "Choose a direct local path without parent traversal",
                ));
            }
        }
        match fs::symlink_metadata(&out) {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(fail(
                    Kind::Unsupported,
                    "Symlink routes are not followed; choose a direct file path",
                ));
            }
            Ok(m) if i + 1 < components.len() && !m.is_dir() => {
                return Err(fail(
                    Kind::Unsupported,
                    "A destination ancestor is not a directory",
                ));
            }
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && i + 1 == components.len() => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(out)
}
/// Resolve only a chooser-granted document portal route in a real Flatpak.
/// The authenticated portal supplies its mountpoint; its canonical target must
/// be the sandbox's per-application FUSE view. All remaining components retain
/// the ordinary no-symlink policy, fingerprints and atomic publication checks.
pub fn chooser_route(path: &Path) -> Result<PathBuf> {
    let original = match route(path) {
        Ok(path) => return Ok(path),
        Err(error) => error,
    };
    if std::env::var_os("FLATPAK_ID").is_none() || !Path::new("/.flatpak-info").is_file() {
        return Err(original);
    }
    use gtk::gio;
    let mount = (|| {
        let proxy = gio::DBusProxy::for_bus_sync(
            gio::BusType::Session,
            gio::DBusProxyFlags::DO_NOT_LOAD_PROPERTIES
                | gio::DBusProxyFlags::DO_NOT_CONNECT_SIGNALS,
            None,
            "org.freedesktop.portal.Documents",
            "/org/freedesktop/portal/documents",
            "org.freedesktop.portal.Documents",
            None::<&gio::Cancellable>,
        )
        .ok()?;
        use gio::prelude::DBusProxyExt;
        let reply = proxy
            .call_sync(
                "GetMountPoint",
                None,
                gio::DBusCallFlags::NONE,
                1500,
                None::<&gio::Cancellable>,
            )
            .ok()?;
        let bytes = reply.child_value(0).get::<Vec<u8>>()?;
        use std::os::unix::ffi::OsStringExt;
        Some(PathBuf::from(std::ffi::OsString::from_vec(
            bytes.strip_suffix(&[0]).unwrap_or(&bytes).to_vec(),
        )))
    })();
    let Some(mount) = mount else {
        return Err(original);
    };
    let view = Path::new("/run/flatpak/doc");
    if !portal_fuse_view(view)? {
        return Err(original);
    }
    portal_file_candidate(path, &mount, view)
}
/// Verify the known sandbox view before accepting its platform-owned root alias.
fn portal_fuse_view(view: &Path) -> Result<bool> {
    let view = route(view)?;
    let file = File::open(view)?;
    fuse_descriptor(&file)
}
/// Inspect the filesystem behind the live descriptor, rather than path spelling.
fn fuse_descriptor(file: &File) -> Result<bool> {
    let mut info = std::mem::MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: live directory descriptor and writable storage for exactly statfs.
    if unsafe { libc::fstatfs(file.as_raw_fd(), info.as_mut_ptr()) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    // SAFETY: successful fstatfs initialized the complete structure.
    Ok(unsafe { info.assume_init() }.f_type == 0x65735546)
}
/// The portal synthesizes its host-path xattr per filename; it is not artwork
/// metadata and cannot be copied to a staging file. Never omit it on ordinary IO.
fn portal_descriptor(file: &File) -> bool {
    if std::env::var_os("FLATPAK_ID").is_none() || !Path::new("/.flatpak-info").is_file() {
        return false;
    }
    let Ok(path) = fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())) else {
        return false;
    };
    let Ok(suffix) = path.strip_prefix("/run/flatpak/doc") else {
        return false;
    };
    let parts = suffix.components().collect::<Vec<_>>();
    parts.len() == 2
        && parts.iter().all(|c| matches!(c, Component::Normal(_)))
        && fuse_descriptor(file).unwrap_or(false)
}
/// Map exactly one grant and filename, never arbitrary nested symlink routes.
fn portal_file_candidate(path: &Path, mount: &Path, view: &Path) -> Result<PathBuf> {
    let rejected = || {
        fail(
            Kind::Unsupported,
            "Choose a direct document-portal file; arbitrary symlink routes remain unsupported",
        )
    };
    let suffix = path.strip_prefix(mount).map_err(|_| rejected())?;
    let parts = suffix.components().collect::<Vec<_>>();
    if parts.len() != 2
        || parts.iter().any(|c| !matches!(c, Component::Normal(_)))
        || fs::canonicalize(mount)? != view
    {
        return Err(rejected());
    }
    route(&view.join(suffix))
}
fn attrs(file: &File) -> Result<BTreeMap<Vec<u8>, Vec<u8>>> {
    let portal = portal_descriptor(file);
    let fd = file.as_raw_fd();
    // SAFETY: null buffer requests only the required length on a live owned descriptor.
    let len = unsafe { libc::flistxattr(fd, std::ptr::null_mut(), 0) };
    if len < 0 {
        let e = std::io::Error::last_os_error();
        if e.raw_os_error() == Some(libc::ENOTSUP) {
            return Ok(BTreeMap::new());
        }
        return Err(e.into());
    }
    if len > 65536 {
        return Err(fail(
            Kind::Unsupported,
            "Extended attribute names exceed the 64KiB budget",
        ));
    }
    let mut names = vec![0u8; len as usize];
    // SAFETY: allocation provides exactly the advertised writable buffer length.
    let actual = unsafe { libc::flistxattr(fd, names.as_mut_ptr().cast(), names.len()) };
    if actual < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    if actual as usize > names.len() {
        return Err(fail(
            Kind::Conflict,
            "Extended attribute names changed while reading",
        ));
    }
    names.truncate(actual as usize);
    let mut result = BTreeMap::new();
    let mut total = 0usize;
    for raw in names.split(|b| *b == 0).filter(|n| !n.is_empty()) {
        if portal && raw == b"user.document-portal.host-path" {
            continue;
        }
        if result.len() >= 1024 {
            return Err(fail(Kind::Unsupported, "Too many extended attributes"));
        }
        let name = CString::new(raw)
            .map_err(|_| fail(Kind::Unsupported, "Invalid extended attribute name"))?;
        // SAFETY: valid descriptor and NUL-terminated name; null requests the size.
        let len = unsafe { libc::fgetxattr(fd, name.as_ptr(), std::ptr::null_mut(), 0) };
        if len < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        total = total.saturating_add(len as usize);
        if len > 65536 || total > 1024 * 1024 {
            return Err(fail(
                Kind::Unsupported,
                "Extended attributes exceed the finite save budget",
            ));
        }
        let mut data = vec![0u8; len as usize];
        // SAFETY: destination allocation matches its passed size.
        let n = unsafe { libc::fgetxattr(fd, name.as_ptr(), data.as_mut_ptr().cast(), data.len()) };
        if n < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        if n as usize > data.len() {
            return Err(fail(
                Kind::Conflict,
                "Extended attribute value changed while reading",
            ));
        }
        data.truncate(n as usize);
        result.insert(raw.to_vec(), data);
    }
    Ok(result)
}
fn identity(m: &fs::Metadata) -> (u64, u64, u64, u32, u32, u32, u64, i64, i64, i64, i64) {
    (
        m.dev(),
        m.ino(),
        m.len(),
        m.mode(),
        m.uid(),
        m.gid(),
        m.nlink(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
    )
}
fn read_file(path: &Path, cancel: &Cancel) -> Result<(Vec<u8>, Fingerprint)> {
    cancel.check()?;
    let mut f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let before = f.metadata()?;
    if !before.is_file() {
        return Err(fail(
            Kind::Unsupported,
            "Only regular local SVG files are supported",
        ));
    }
    if before.len() > MAX_BYTES as u64 {
        return Err(fail(
            Kind::Unsupported,
            "SVG exceeds the 32MiB source budget",
        ));
    }
    let mut data = Vec::new();
    let mut chunk = [0u8; 65536];
    loop {
        cancel.check()?;
        let n = f.read(&mut chunk[..(MAX_BYTES + 1 - data.len()).min(65536)])?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&chunk[..n]);
        if data.len() > MAX_BYTES {
            return Err(fail(
                Kind::Unsupported,
                "SVG exceeds the 32MiB source budget",
            ));
        }
    }
    let attributes = attrs(&f)?;
    let after = f.metadata()?;
    if identity(&before) != identity(&after) {
        return Err(fail(
            Kind::Conflict,
            "File changed while reading; try Open again",
        ));
    }
    let fp = Fingerprint {
        dev: after.dev(),
        ino: after.ino(),
        size: after.len(),
        mode: after.mode(),
        uid: after.uid(),
        gid: after.gid(),
        links: after.nlink(),
        modified: (after.mtime(), after.mtime_nsec()),
        changed: (after.ctime(), after.ctime_nsec()),
        hash: Sha256::digest(&data).into(),
        attrs: attributes,
    };
    Ok((data, fp))
}
pub fn observe(path: &Path, cancel: &Cancel) -> Result<Binding> {
    let path = route(path)?;
    let expected = match fs::symlink_metadata(&path) {
        Ok(_) => Some(read_file(&path, cancel)?.1),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    Ok(Binding { path, expected })
}
pub fn open(path: &Path, cancel: &Cancel) -> Result<Opened> {
    let path = route(path)?;
    let (data, expected) = read_file(&path, cancel)?;
    let text = String::from_utf8(data)
        .map_err(|_| fail(Kind::Unsupported, "SVG must use UTF-8 encoding"))?;
    cancel.check()?;
    let document = SvgDocument::parse(text)
        .map_err(|e| fail(Kind::Unsupported, format!("Invalid SVG: {e}")))?;
    cancel.check()?;
    Ok(Opened {
        document,
        binding: Binding {
            path,
            expected: Some(expected),
        },
    })
}
fn validate_security(expected: &Option<Fingerprint>) -> Result<()> {
    if let Some(fp) = expected {
        // SAFETY: geteuid has no preconditions and does not mutate process state.
        if fp.uid != unsafe { libc::geteuid() }
            || fp.links != 1
            || fp.mode & 0o7000 != 0
            || fp.mode & 0o200 == 0
        {
            return Err(fail(
                Kind::Unsupported,
                "Save requires an owned, singly-linked file without special mode bits; use Save As",
            ));
        }
        for key in fp.attrs.keys() {
            if !(key.starts_with(b"user.")
                || key == b"security.selinux"
                || key == b"system.posix_acl_access")
            {
                return Err(fail(
                    Kind::Unsupported,
                    format!(
                        "Unsupported security metadata {}; use a new Save As destination",
                        String::from_utf8_lossy(key)
                    ),
                ));
            }
        }
    }
    Ok(())
}
fn preserve(file: &File, expected: &Option<Fingerprint>) -> Result<()> {
    if let Some(fp) = expected {
        // SAFETY: valid owned temporary descriptor. Keep owner, request original group.
        if unsafe { libc::fchown(file.as_raw_fd(), !0, fp.gid) } != 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        file.set_permissions(fs::Permissions::from_mode(fp.mode & 0o777))?;
        let initial = attrs(file)?;
        for (raw, data) in &fp.attrs {
            if initial.get(raw) == Some(data) {
                continue;
            }
            let name = CString::new(raw.as_slice())
                .map_err(|_| fail(Kind::Unsupported, "Invalid attribute name"))?;
            // SAFETY: valid descriptor/name and correctly sized immutable data buffer.
            if unsafe {
                libc::fsetxattr(
                    file.as_raw_fd(),
                    name.as_ptr(),
                    data.as_ptr().cast(),
                    data.len(),
                    0,
                )
            } != 0
            {
                return Err(std::io::Error::last_os_error().into());
            }
        }
        if initial.contains_key(b"system.posix_acl_access".as_slice())
            && !fp.attrs.contains_key(b"system.posix_acl_access".as_slice())
        {
            let name = c"system.posix_acl_access";
            // SAFETY: live owned staging descriptor and a static NUL-terminated name.
            if unsafe { libc::fremovexattr(file.as_raw_fd(), name.as_ptr()) } != 0 {
                return Err(std::io::Error::last_os_error().into());
            }
        }
        // Never silently change observable labels, ACLs, ordinary ownership or modes.
        if attrs(file)? != fp.attrs
            || file.metadata()?.mode() & 0o777 != fp.mode & 0o777
            || file.metadata()?.uid() != fp.uid
            || file.metadata()?.gid() != fp.gid
        {
            return Err(fail(
                Kind::Unsupported,
                "Destination security attributes cannot be preserved exactly",
            ));
        }
    } else {
        // Newly-created files use mode0600; inherited directory security labels/ACL remain native.
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}
static SERIAL: AtomicU64 = AtomicU64::new(1);
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Create,
    Write,
    Flush,
    Metadata,
    Sync,
    Publish,
    DirectorySync,
}
fn fault(stage: Stage, wanted: Option<Stage>) -> Result<()> {
    if wanted == Some(stage) {
        Err(fail(Kind::Io, format!("Injected {stage:?} failure")))
    } else {
        Ok(())
    }
}
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_file(&self.0)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!(
                "Owned Save temporary cleanup failed for {}: {e}",
                self.0.display()
            );
        }
    }
}
/// Check-to-rename detects ordinary conflicts, not hostile concurrent compare-and-swap.
pub fn write(binding: &Binding, source: &str, cancel: &Cancel) -> Result<Published> {
    write_testable(binding, source, cancel, None)
}
fn write_testable(
    binding: &Binding,
    source: &str,
    cancel: &Cancel,
    injected: Option<Stage>,
) -> Result<Published> {
    write_hook(binding, source, cancel, injected, || {})
}
fn write_hook(
    binding: &Binding,
    source: &str,
    cancel: &Cancel,
    injected: Option<Stage>,
    before_publish: impl FnOnce(),
) -> Result<Published> {
    write_hooks(binding, source, cancel, injected, before_publish, || {})
}
fn write_hooks(
    binding: &Binding,
    source: &str,
    cancel: &Cancel,
    injected: Option<Stage>,
    before_publish: impl FnOnce(),
    after_publish: impl FnOnce(),
) -> Result<Published> {
    if source.len() > MAX_BYTES {
        return Err(fail(Kind::Unsupported, "SVG exceeds the source budget"));
    }
    cancel.check()?;
    validate_security(&binding.expected)?;
    let actual = observe(&binding.path, cancel)?;
    if actual.expected != binding.expected {
        return Err(fail(
            Kind::Conflict,
            "Destination changed since it was opened or chosen",
        ));
    }
    let parent = binding
        .path
        .parent()
        .ok_or_else(|| fail(Kind::Unsupported, "Destination has no parent"))?;
    fault(Stage::Create, injected)?;
    let mut attempts = 0;
    let (mut f, temp) = loop {
        if attempts >= 128 {
            return Err(fail(
                Kind::Io,
                "Cannot allocate a unique staging file after128 attempts",
            ));
        }
        attempts += 1;
        let p = parent.join(format!(
            ".bezziator-{}-{}.tmp",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&p)
        {
            Ok(f) => break (f, Temp(p)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    };
    let mut result = (|| -> Result<Published> {
        for chunk in source.as_bytes().chunks(65536) {
            cancel.check()?;
            f.write_all(chunk)?;
            fault(Stage::Write, injected)?;
        }
        fault(Stage::Flush, injected)?;
        f.flush()?;
        fault(Stage::Metadata, injected)?;
        preserve(&f, &binding.expected)?;
        fault(Stage::Sync, injected)?;
        f.sync_all()?;
        before_publish();
        cancel.check()?;
        if observe(&binding.path, cancel)?.expected != binding.expected {
            return Err(fail(Kind::Conflict, "Destination changed during Save"));
        }
        let staged = f.metadata()?;
        let staged_attrs = attrs(&f)?;
        let hash: [u8; 32] = Sha256::digest(source.as_bytes()).into();
        fault(Stage::Publish, injected)?;
        cancel.check()?;
        if binding.expected.is_some() {
            fs::rename(&temp.0, &binding.path)?;
        } else {
            // hard_link is atomic no-clobber within this directory; the staging link is then removed.
            fs::hard_link(&temp.0, &binding.path).map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    fail(Kind::Conflict, "Destination was created by another writer")
                } else {
                    e.into()
                }
            })?;
        }
        let mut uncertainty = None;
        if let Err(e) = fs::remove_file(&temp.0)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            uncertainty = Some(format!("Published, but temporary cleanup failed: {e}"))
        }
        if let Err(e) = fault(Stage::DirectorySync, injected).and_then(|_| {
            File::open(parent)
                .and_then(|d| d.sync_all())
                .map_err(Error::from)
        }) {
            uncertainty = Some(format!("Published; directory durability is uncertain: {e}"))
        }
        after_publish();
        let binding = match observe(&binding.path, &Cancel::default()) {
            Ok(b)
                if b.expected.as_ref().is_some_and(|fp| {
                    fp.dev == staged.dev()
                        && fp.ino == staged.ino()
                        && fp.hash == hash
                        && fp.size == source.len() as u64
                        && fp.mode == staged.mode()
                        && fp.uid == staged.uid()
                        && fp.gid == staged.gid()
                        && fp.links == 1
                        && fp.attrs == staged_attrs
                }) =>
            {
                Some(b)
            }
            Ok(_) => {
                uncertainty=Some("Published, but another writer changed the destination before verification; reload or choose another destination".into());
                None
            }
            Err(e) => {
                uncertainty = Some(format!(
                    "Published, but destination identity cannot be rechecked: {e}"
                ));
                None
            }
        };
        Ok(Published {
            binding,
            uncertainty,
        })
    })();
    if let Err(cleanup) = fs::remove_file(&temp.0)
        && cleanup.kind() != std::io::ErrorKind::NotFound
    {
        match &mut result {
            Err(e) => e
                .message
                .push_str(&format!("; owned temporary cleanup also failed: {cleanup}")),
            Ok(p) => {
                p.uncertainty = Some(format!("Published; temporary cleanup failed: {cleanup}"))
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Dir(PathBuf);
    impl Dir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!(
                "bezziator-file-test-{}-{}",
                std::process::id(),
                SERIAL.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&p).unwrap();
            Self(p)
        }
        fn path(&self) -> PathBuf {
            self.0.join("drawing.svg")
        }
        fn temps(&self) -> usize {
            fs::read_dir(&self.0)
                .unwrap()
                .filter_map(|e| e.ok())
                .filter(|e| e.file_name().to_string_lossy().starts_with(".bezziator-"))
                .count()
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap()
        }
    }
    const SVG: &str =
        "<svg xmlns='http://www.w3.org/2000/svg'><path d='M0 0 L1 1'/><!--opaque--></svg>";
    #[test]
    fn exact_native_existing_new_modes_and_atomic_failures() {
        let d = Dir::new();
        let p = d.path();
        let c = Cancel::default();
        let absent = observe(&p, &c).unwrap();
        let receipt = write(&absent, SVG, &c).unwrap();
        assert!(receipt.uncertainty.is_none());
        assert_eq!(fs::read_to_string(&p).unwrap(), SVG);
        assert_eq!(fs::metadata(&p).unwrap().mode() & 0o777, 0o600);
        fs::set_permissions(&p, fs::Permissions::from_mode(0o640)).unwrap();
        for stage in [
            Stage::Create,
            Stage::Write,
            Stage::Flush,
            Stage::Metadata,
            Stage::Sync,
            Stage::Publish,
        ] {
            let b = observe(&p, &c).unwrap();
            let before = fs::read(&p).unwrap();
            assert!(write_testable(&b, &"x".repeat(140000), &c, Some(stage)).is_err());
            assert_eq!(fs::read(&p).unwrap(), before);
            assert_eq!(d.temps(), 0);
        }
        let b = observe(&p, &c).unwrap();
        let changed = SVG.replace("L1 1", "L2 3");
        let published = write(&b, &changed, &c).unwrap();
        assert!(published.binding.is_some());
        assert!(published.uncertainty.is_none());
        assert_eq!(fs::metadata(&p).unwrap().mode() & 0o777, 0o640);
        assert_eq!(open(&p, &c).unwrap().document.source(), changed);
        assert_eq!(d.temps(), 0);
    }
    #[test]
    fn conflict_cancel_no_clobber_and_post_publication_uncertainty() {
        let d = Dir::new();
        let p = d.path();
        let c = Cancel::default();
        fs::write(&p, SVG).unwrap();
        let b = observe(&p, &c).unwrap();
        fs::write(&p, "external").unwrap();
        assert_eq!(write(&b, SVG, &c).unwrap_err().kind, Kind::Conflict);
        assert_eq!(fs::read_to_string(&p).unwrap(), "external");
        fs::write(&p, SVG).unwrap();
        let b = observe(&p, &c).unwrap();
        let cancel = Cancel::default();
        assert_eq!(
            write_hook(&b, "changed", &cancel, None, || cancel.cancel())
                .unwrap_err()
                .kind,
            Kind::Cancelled
        );
        assert_eq!(fs::read_to_string(&p).unwrap(), SVG);
        assert_eq!(d.temps(), 0);
        let b = observe(&p, &c).unwrap();
        assert_eq!(
            write_hook(&b, "changed", &c, None, || {
                fs::remove_file(&p).unwrap();
                fs::write(&p, SVG).unwrap();
            })
            .unwrap_err()
            .kind,
            Kind::Conflict
        );
        assert_eq!(fs::read_to_string(&p).unwrap(), SVG);
        fs::remove_file(&p).unwrap();
        let b = observe(&p, &c).unwrap();
        assert_eq!(
            write_hook(&b, "changed", &c, None, || fs::write(&p, "creator")
                .unwrap())
            .unwrap_err()
            .kind,
            Kind::Conflict
        );
        assert_eq!(fs::read_to_string(&p).unwrap(), "creator");
        let b = observe(&p, &c).unwrap();
        let result = write_testable(&b, SVG, &c, Some(Stage::DirectorySync)).unwrap();
        assert!(result.uncertainty.is_some());
        assert_eq!(fs::read_to_string(&p).unwrap(), SVG);
        assert_eq!(d.temps(), 0);
    }
    #[test]
    fn bounded_open_and_alias_guards() {
        let d = Dir::new();
        let p = d.path();
        let c = Cancel::default();
        for bytes in [
            b"not xml".as_slice(),
            b"\xff\xfe".as_slice(),
            b"<!DOCTYPE svg><svg/>".as_slice(),
        ] {
            fs::write(&p, bytes).unwrap();
            assert!(open(&p, &c).is_err());
        }
        let f = File::create(&p).unwrap();
        f.set_len((MAX_BYTES + 1) as u64).unwrap();
        assert!(open(&p, &c).is_err());
        assert!(open(&d.0, &c).is_err());
        fs::write(&p, SVG).unwrap();
        let alias = d.0.join("alias.svg");
        std::os::unix::fs::symlink(&p, &alias).unwrap();
        assert!(open(&alias, &c).is_err());
        assert!(observe(&alias, &c).is_err());
        fs::remove_file(&alias).unwrap();
        fs::hard_link(&p, &alias).unwrap();
        let b = observe(&p, &c).unwrap();
        assert_eq!(write(&b, "change", &c).unwrap_err().kind, Kind::Unsupported);
        assert_eq!(fs::read_to_string(&alias).unwrap(), SVG);
        fs::remove_file(alias).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o444)).unwrap();
        let b = observe(&p, &c).unwrap();
        assert!(write(&b, "change", &c).is_err());
        assert_eq!(fs::read_to_string(&p).unwrap(), SVG);
    }
    /// The one platform root alias can resolve; file/extra-directory aliases,
    /// traversal, and another mount's files retain the existing route guard.
    #[test]
    fn document_portal_root_resolution_keeps_regular_alias_guards() {
        let d = Dir::new();
        let view = d.0.join("view");
        fs::create_dir_all(view.join("grant")).unwrap();
        let file = view.join("grant/art.svg");
        fs::write(&file, SVG).unwrap();
        let mount = d.0.join("portal");
        std::os::unix::fs::symlink(&view, &mount).unwrap();
        let chosen = mount.join("grant/art.svg");
        assert!(route(&chosen).is_err());
        let resolved = portal_file_candidate(&chosen, &mount, &view).unwrap();
        assert_eq!(resolved, file);
        let c = Cancel::default();
        let opened = open(&resolved, &c).unwrap();
        assert_eq!(opened.document.source(), SVG);
        std::os::unix::fs::symlink(&file, view.join("grant/alias.svg")).unwrap();
        for candidate in [
            mount.join("grant/alias.svg"),
            mount.join("grant/../art.svg"),
            mount.join("grant/sub/art.svg"),
            file.clone(),
        ] {
            assert!(portal_file_candidate(&candidate, &mount, &view).is_err());
        }
        assert!(portal_file_candidate(&chosen, &mount, &d.0).is_err());
        assert_eq!(fs::read_to_string(file).unwrap(), SVG);
    }
    #[test]
    fn observable_extended_attributes_and_acl_preserved() {
        let d = Dir::new();
        let p = d.path();
        let c = Cancel::default();
        fs::write(&p, SVG).unwrap();
        let f = OpenOptions::new().read(true).write(true).open(&p).unwrap();
        for (name, data) in [
            (c"user.bezziator-test", b"value\0bytes".as_slice()),
            (c"user.empty", b"".as_slice()),
            (
                c"user.document-portal.host-path",
                b"ordinary user metadata".as_slice(),
            ),
        ] {
            // SAFETY: test owns descriptor and valid name/data buffers.
            assert_eq!(
                unsafe {
                    libc::fsetxattr(
                        f.as_raw_fd(),
                        name.as_ptr(),
                        data.as_ptr().cast(),
                        data.len(),
                        0,
                    )
                },
                0
            );
        }
        // Linux POSIX ACL xattr, version2: owner rw, named current uid r,
        // group r, mask r, other none. Nontrivial entry keeps an actual ACL.
        let mut acl = 2u32.to_le_bytes().to_vec();
        for (tag, perm, id) in [
            (1u16, 6u16, u32::MAX),
            (2, 4, unsafe { libc::geteuid() }),
            (4, 4, u32::MAX),
            (16, 4, u32::MAX),
            (32, 0, u32::MAX),
        ] {
            acl.extend(tag.to_le_bytes());
            acl.extend(perm.to_le_bytes());
            acl.extend(id.to_le_bytes());
        }
        // SAFETY: live owned test file, valid Linux ACL buffer and static attribute name.
        assert_eq!(
            unsafe {
                libc::fsetxattr(
                    f.as_raw_fd(),
                    c"system.posix_acl_access".as_ptr(),
                    acl.as_ptr().cast(),
                    acl.len(),
                    0,
                )
            },
            0
        );
        let b = observe(&p, &c).unwrap();
        assert!(
            b.expected
                .as_ref()
                .unwrap()
                .attrs
                .contains_key(b"system.posix_acl_access".as_slice())
        );
        let result = write(&b, SVG, &c).unwrap();
        assert!(result.uncertainty.is_none());
        assert_eq!(
            result.binding.unwrap().expected.unwrap().attrs,
            b.expected.unwrap().attrs
        );
    }
    #[test]
    fn post_publish_external_replacement_is_not_accepted_as_saved_identity() {
        let d = Dir::new();
        let p = d.path();
        let c = Cancel::default();
        fs::write(&p, SVG).unwrap();
        let b = observe(&p, &c).unwrap();
        let outcome = write_hooks(
            &b,
            "our ticket",
            &c,
            None,
            || {},
            || {
                fs::remove_file(&p).unwrap();
                fs::write(&p, "another editor").unwrap();
            },
        )
        .unwrap();
        assert!(outcome.uncertainty.is_some());
        assert!(outcome.binding.is_none());
        assert_eq!(fs::read_to_string(p).unwrap(), "another editor");
        assert_eq!(d.temps(), 0);
    }
    #[test]
    fn inherited_default_acl_does_not_change_preexisting_acl_absence() {
        let d = Dir::new();
        let p = d.path();
        let c = Cancel::default();
        fs::write(&p, SVG).unwrap();
        let b = observe(&p, &c).unwrap();
        assert!(
            !b.expected
                .as_ref()
                .unwrap()
                .attrs
                .contains_key(b"system.posix_acl_access".as_slice())
        );
        let directory = File::open(&d.0).unwrap();
        let mut acl = 2u32.to_le_bytes().to_vec();
        for (tag, perm, id) in [
            (1u16, 7u16, u32::MAX),
            (2, 4, unsafe { libc::geteuid() }),
            (4, 5, u32::MAX),
            (16, 5, u32::MAX),
            (32, 0, u32::MAX),
        ] {
            acl.extend(tag.to_le_bytes());
            acl.extend(perm.to_le_bytes());
            acl.extend(id.to_le_bytes());
        }
        // SAFETY: owned directory and valid Linux default-ACL buffer.
        assert_eq!(
            unsafe {
                libc::fsetxattr(
                    directory.as_raw_fd(),
                    c"system.posix_acl_default".as_ptr(),
                    acl.as_ptr().cast(),
                    acl.len(),
                    0,
                )
            },
            0
        );
        let result = write(&b, SVG, &c).unwrap();
        assert!(result.uncertainty.is_none());
        assert_eq!(
            result.binding.unwrap().expected.unwrap().attrs,
            b.expected.unwrap().attrs
        );
    }
    #[test]
    fn observable_metadata_change_is_a_conflict_and_unknown_security_is_guarded() {
        let d = Dir::new();
        let p = d.path();
        let c = Cancel::default();
        fs::write(&p, SVG).unwrap();
        let b = observe(&p, &c).unwrap();
        let f = File::open(&p).unwrap();
        // SAFETY: owned file, valid static name and one-byte payload.
        assert_eq!(
            unsafe {
                libc::fsetxattr(
                    f.as_raw_fd(),
                    c"user.external".as_ptr(),
                    b"x".as_ptr().cast(),
                    1,
                    0,
                )
            },
            0
        );
        assert_eq!(write(&b, "changed", &c).unwrap_err().kind, Kind::Conflict);
        assert_eq!(fs::read_to_string(&p).unwrap(), SVG);
        assert_eq!(d.temps(), 0);
        let mut state = observe(&p, &c).unwrap().expected.unwrap();
        state.attrs.insert(b"security.capability".to_vec(), vec![1]);
        assert_eq!(
            validate_security(&Some(state)).unwrap_err().kind,
            Kind::Unsupported
        );
    }
}
