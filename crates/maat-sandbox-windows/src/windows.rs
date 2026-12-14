use std::ffi::{OsStr, OsString, c_void};
use std::os::windows::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, HANDLE, HANDLE_FLAG_INHERIT,
    INVALID_HANDLE_VALUE, LocalFree, SetHandleInformation, WAIT_ABANDONED, WAIT_OBJECT_0,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSidToSidW, EXPLICIT_ACCESS_W, GRANT_ACCESS, GetNamedSecurityInfoW,
    NO_MULTIPLE_TRUSTEE, SE_FILE_OBJECT, SetEntriesInAclW, SetNamedSecurityInfoW, TRUSTEE_IS_SID,
    TRUSTEE_IS_WELL_KNOWN_GROUP, TRUSTEE_W,
};
use windows_sys::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};
use windows_sys::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, FreeSid, NO_INHERITANCE, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_CAPABILITIES, SID_AND_ATTRIBUTES, SUB_CONTAINERS_AND_OBJECTS_INHERIT,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ALL_ACCESS, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ,
};
use windows_sys::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_BASIC_UI_RESTRICTIONS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicUIRestrictions, JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows_sys::Win32::System::SystemServices::{JOB_OBJECT_UILIMIT_ALL, SE_GROUP_ENABLED};
use windows_sys::Win32::System::Threading::{
    CREATE_SUSPENDED, CreateMutexW, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE, InitializeProcThreadAttributeList,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
    PROCESS_INFORMATION, ReleaseMutex, ResumeThread, STARTF_USESTDHANDLES, STARTUPINFOEXW,
    TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
};

use crate::{Confinement, Error, MAX_PROCESSES, PROFILE, append_arg, is_executable};

/// Well-known capability SIDs: `internetClient` and `privateNetworkClientServer`.
const NETWORK_CAPABILITIES: [&str; 2] = ["S-1-15-3-1", "S-1-15-3-3"];

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

fn last_error(what: &str) -> String {
    format!("{what} failed: {}", std::io::Error::last_os_error())
}

fn unavailable(what: &str) -> Error {
    Error::Unavailable(last_error(what))
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: the handle was returned open by the system and is closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// A SID allocated by `CreateAppContainerProfile` or its derivation.
struct ContainerSid(PSID);

impl Drop for ContainerSid {
    fn drop(&mut self) {
        // SAFETY: the SID was allocated by the system for the caller to free with `FreeSid`.
        unsafe { FreeSid(self.0) };
    }
}

/// Memory the system allocated with `LocalAlloc` for the caller to free.
struct Local(*mut c_void);

impl Drop for Local {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the pointer came from a call documented to require `LocalFree`.
            unsafe { LocalFree(self.0) };
        }
    }
}

/// Holds a session-wide mutex while the profile is created, so a process that
/// finds the profile already existing does not start a plugin in it before the
/// process creating it has finished.
struct ProfileLock(OwnedHandle);

impl ProfileLock {
    fn acquire() -> Result<Self, Error> {
        let name = wide(OsStr::new("Local\\maat.plugin.profile"));
        // SAFETY: `name` is NUL-terminated; no security attributes; not owned initially.
        let handle = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return Err(unavailable("CreateMutexW"));
        }
        let handle = OwnedHandle(handle);
        // SAFETY: the handle is a valid mutex.
        let waited = unsafe { WaitForSingleObject(handle.0, INFINITE) };
        // An abandoned mutex (`WAIT_ABANDONED`) is still owned by this thread.
        if waited != WAIT_OBJECT_0 && waited != WAIT_ABANDONED {
            return Err(unavailable("waiting for the AppContainer profile"));
        }
        Ok(Self(handle))
    }
}

impl Drop for ProfileLock {
    fn drop(&mut self) {
        // SAFETY: this thread owns the mutex, acquired in `acquire`.
        unsafe { ReleaseMutex(self.0.0) };
    }
}

fn container_sid() -> Result<ContainerSid, Error> {
    let _lock = ProfileLock::acquire()?;
    let name = wide(OsStr::new(PROFILE));
    let display = wide(OsStr::new("MAAT plugin"));
    let mut sid: PSID = null_mut();
    // SAFETY: the strings are NUL-terminated and outlive the call; no
    // capabilities are passed; `sid` receives a SID the caller frees.
    let created = unsafe {
        CreateAppContainerProfile(
            name.as_ptr(),
            display.as_ptr(),
            display.as_ptr(),
            null(),
            0,
            &raw mut sid,
        )
    };
    #[allow(clippy::cast_possible_wrap)]
    let exists = 0x8007_0000_u32 as i32 | ERROR_ALREADY_EXISTS.cast_signed();
    if created == exists {
        // SAFETY: as above, for an existing profile.
        let derived =
            unsafe { DeriveAppContainerSidFromAppContainerName(name.as_ptr(), &raw mut sid) };
        if derived != 0 {
            return Err(Error::Unavailable(format!(
                "cannot derive the {PROFILE} AppContainer SID: {derived:#x}"
            )));
        }
    } else if created != 0 {
        return Err(Error::Unavailable(format!(
            "cannot create the {PROFILE} AppContainer profile: {created:#x}"
        )));
    }
    Ok(ContainerSid(sid))
}

fn capabilities(network: bool) -> Result<Vec<Local>, Error> {
    if !network {
        return Ok(Vec::new());
    }
    NETWORK_CAPABILITIES
        .iter()
        .map(|text| {
            let text = wide(OsStr::new(text));
            let mut sid: PSID = null_mut();
            // SAFETY: the string is NUL-terminated; `sid` receives memory freed with `LocalFree`.
            let ok = unsafe { ConvertStringSidToSidW(text.as_ptr(), &raw mut sid) };
            if ok == 0 {
                Err(unavailable("ConvertStringSidToSidW"))
            } else {
                Ok(Local(sid))
            }
        })
        .collect()
}

/// # Safety
///
/// `acl` must be null or point to a valid ACL that outlives `'a`.
unsafe fn acl_bytes<'a>(acl: *const ACL) -> Option<&'a [u8]> {
    if acl.is_null() {
        return None;
    }
    // SAFETY: a valid ACL starts with its header.
    let size = usize::from(unsafe { (*acl).AclSize });
    // SAFETY: `AclSize` covers the whole ACL, which outlives `'a`.
    Some(unsafe { std::slice::from_raw_parts(acl.cast::<u8>(), size) })
}

/// Grants the container `access` to `path` and, for a directory, to
/// everything below it. Paths that already grant it are left untouched, so
/// the recursive update runs once per path.
fn grant(sid: &ContainerSid, path: &Path, access: u32) -> Result<(), Error> {
    let Ok(metadata) = std::fs::metadata(path) else {
        return Ok(());
    };
    let name = wide(path.as_os_str());
    let mut dacl: *mut ACL = null_mut();
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: `name` is NUL-terminated; the DACL points into the descriptor,
    // which is freed by `Local` after its last use below.
    let status = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &raw mut dacl,
            null_mut(),
            &raw mut descriptor,
        )
    };
    let descriptor = Local(descriptor);
    if status != ERROR_SUCCESS {
        return Err(Error::Unavailable(format!(
            "cannot read the permissions of {}: error {status}",
            path.display()
        )));
    }
    let entry = EXPLICIT_ACCESS_W {
        grfAccessPermissions: access,
        grfAccessMode: GRANT_ACCESS,
        grfInheritance: if metadata.is_dir() {
            SUB_CONTAINERS_AND_OBJECTS_INHERIT
        } else {
            NO_INHERITANCE
        },
        Trustee: TRUSTEE_W {
            pMultipleTrustee: null_mut(),
            MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_WELL_KNOWN_GROUP,
            ptstrName: sid.0.cast(),
        },
    };
    let mut updated: *mut ACL = null_mut();
    // SAFETY: one valid entry; the old DACL is valid or null; the new ACL is freed by `Local`.
    let status = unsafe { SetEntriesInAclW(1, &raw const entry, dacl, &raw mut updated) };
    let updated = Local(updated.cast());
    if status != ERROR_SUCCESS {
        return Err(Error::Unavailable(format!(
            "cannot extend the permissions of {}: error {status}",
            path.display()
        )));
    }
    // SAFETY: `dacl` lives in `descriptor`, which is alive here.
    let before = unsafe { acl_bytes(dacl) };
    // SAFETY: `updated` is alive here.
    let after = unsafe { acl_bytes(updated.0.cast()) };
    if before.is_some() && before == after {
        return Ok(());
    }
    drop(descriptor);
    // SAFETY: `name` is NUL-terminated and `updated` is a valid ACL.
    let status = unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            updated.0.cast(),
            null(),
        )
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(Error::Unavailable(format!(
            "cannot grant the plugin access to {}: error {status}",
            path.display()
        )))
    }
}

fn job() -> Result<OwnedHandle, Error> {
    // SAFETY: an unnamed job with default security.
    let handle = unsafe { CreateJobObjectW(null(), null()) };
    if handle.is_null() {
        return Err(unavailable("CreateJobObjectW"));
    }
    let job = OwnedHandle(handle);
    // SAFETY: the structure is plain data for which all zeroes is valid.
    let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION
        | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
    limits.BasicLimitInformation.ActiveProcessLimit = MAX_PROCESSES;
    let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS {
        UIRestrictionsClass: JOB_OBJECT_UILIMIT_ALL,
    };
    #[allow(clippy::cast_possible_truncation)]
    // SAFETY: the pointer and size describe `limits`.
    let ok = unsafe {
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    };
    if ok == 0 {
        return Err(unavailable("limiting the plugin's job"));
    }
    #[allow(clippy::cast_possible_truncation)]
    // SAFETY: the pointer and size describe `ui`.
    let ok = unsafe {
        SetInformationJobObject(
            job.0,
            JobObjectBasicUIRestrictions,
            (&raw const ui).cast(),
            size_of::<JOBOBJECT_BASIC_UI_RESTRICTIONS>() as u32,
        )
    };
    if ok == 0 {
        return Err(unavailable("restricting the plugin's desktop access"));
    }
    Ok(job)
}

/// The standard handles to pass on, made inheritable. Only these are
/// inherited, through `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`.
fn std_handles() -> [HANDLE; 3] {
    [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|which| {
        // SAFETY: querying a standard handle has no preconditions.
        let handle = unsafe { GetStdHandle(which) };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return null_mut();
        }
        // SAFETY: `handle` is a valid handle owned by this process.
        let ok = unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) };
        if ok == 0 { null_mut() } else { handle }
    })
}

struct AttributeList {
    buffer: Vec<usize>,
}

impl AttributeList {
    fn new(count: u32) -> Result<Self, Error> {
        let mut size = 0;
        // SAFETY: a null list asks only for the required size.
        unsafe { InitializeProcThreadAttributeList(null_mut(), count, 0, &raw mut size) };
        let mut buffer = vec![0_usize; size.div_ceil(size_of::<usize>())];
        // SAFETY: `buffer` is aligned and at least `size` bytes long.
        let ok = unsafe {
            InitializeProcThreadAttributeList(buffer.as_mut_ptr().cast(), count, 0, &raw mut size)
        };
        if ok == 0 {
            return Err(unavailable("InitializeProcThreadAttributeList"));
        }
        Ok(Self { buffer })
    }

    fn as_ptr(&mut self) -> *mut c_void {
        self.buffer.as_mut_ptr().cast()
    }

    /// # Safety
    ///
    /// `value` must point to `size` bytes that stay valid until the process
    /// has been created.
    unsafe fn set(
        &mut self,
        attribute: u32,
        value: *const c_void,
        size: usize,
    ) -> Result<(), Error> {
        // SAFETY: the list is initialised and the caller keeps `value` alive.
        let ok = unsafe {
            UpdateProcThreadAttribute(
                self.as_ptr(),
                0,
                attribute as usize,
                value,
                size,
                null_mut(),
                null(),
            )
        };
        if ok == 0 {
            Err(unavailable("UpdateProcThreadAttribute"))
        } else {
            Ok(())
        }
    }
}

impl Drop for AttributeList {
    fn drop(&mut self) {
        // SAFETY: the list was initialised in `new`.
        unsafe { DeleteProcThreadAttributeList(self.as_ptr()) };
    }
}

fn resolve(program: &OsStr) -> Result<PathBuf, Error> {
    let named = Path::new(program);
    let bare = named.components().count() == 1 && !named.has_root();
    let dirs: Vec<PathBuf> = if bare {
        std::env::var_os("PATH")
            .map_or_else(Vec::new, |path| std::env::split_paths(&path).collect())
    } else {
        vec![PathBuf::new()]
    };
    for dir in dirs {
        let candidate = dir.join(named);
        for path in [candidate.clone(), candidate.with_extension("exe")] {
            if path.is_file() {
                return if is_executable(&path) {
                    Ok(path)
                } else {
                    Err(Error::Failed(format!(
                        "{} is not an .exe; a confined plugin must name an executable, for example `cmd.exe /d /c script.cmd`",
                        path.display()
                    )))
                };
            }
        }
    }
    Err(Error::Failed(format!(
        "cannot find `{}`",
        program.to_string_lossy()
    )))
}

pub(crate) fn run(
    confinement: &Confinement<'_>,
    program: &OsStr,
    args: &[OsString],
) -> Result<u32, Error> {
    let application = resolve(program)?;
    let sid = container_sid()?;
    for path in confinement.read {
        grant(&sid, path, FILE_GENERIC_READ | FILE_GENERIC_EXECUTE)?;
    }
    for path in confinement.write {
        grant(&sid, path, FILE_ALL_ACCESS)?;
    }
    let capabilities = capabilities(confinement.network)?;
    let mut entries: Vec<SID_AND_ATTRIBUTES> = capabilities
        .iter()
        .map(|c| SID_AND_ATTRIBUTES {
            Sid: c.0,
            Attributes: SE_GROUP_ENABLED.cast_unsigned(),
        })
        .collect();
    #[allow(clippy::cast_possible_truncation)]
    let security = SECURITY_CAPABILITIES {
        AppContainerSid: sid.0,
        Capabilities: if entries.is_empty() {
            null_mut()
        } else {
            entries.as_mut_ptr()
        },
        CapabilityCount: entries.len() as u32,
        Reserved: 0,
    };
    let code = start(&application, args, &security)?;
    drop(entries);
    drop(capabilities);
    Ok(code)
}

/// Starts the program suspended in a new job, then lets it run and waits.
fn start(
    application: &Path,
    args: &[OsString],
    security: &SECURITY_CAPABILITIES,
) -> Result<u32, Error> {
    let job = job()?;
    let [stdin, stdout, stderr] = std_handles();
    let mut inherited: Vec<HANDLE> = Vec::new();
    for handle in [stdin, stdout, stderr] {
        if !handle.is_null() && !inherited.contains(&handle) {
            inherited.push(handle);
        }
    }
    let mut attributes = AttributeList::new(if inherited.is_empty() { 1 } else { 2 })?;
    // SAFETY: `security` and the SIDs it points to outlive this function,
    // which creates the process.
    unsafe {
        attributes.set(
            PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
            std::ptr::from_ref(security).cast(),
            size_of::<SECURITY_CAPABILITIES>(),
        )?;
    }
    if !inherited.is_empty() {
        // SAFETY: `inherited` lives until the end of this function.
        unsafe {
            attributes.set(
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                inherited.as_ptr().cast(),
                inherited.len() * size_of::<HANDLE>(),
            )?;
        }
    }

    // SAFETY: the structure is plain data for which all zeroes is valid.
    let mut startup: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
    #[allow(clippy::cast_possible_truncation)]
    {
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    }
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = stdin;
    startup.StartupInfo.hStdOutput = stdout;
    startup.StartupInfo.hStdError = stderr;
    startup.lpAttributeList = attributes.as_ptr();

    let mut line = Vec::new();
    append_arg(
        &mut line,
        &application.as_os_str().encode_wide().collect::<Vec<_>>(),
    );
    for arg in args {
        append_arg(&mut line, &arg.encode_wide().collect::<Vec<_>>());
    }
    line.push(0);
    let application_name = wide(application.as_os_str());

    // SAFETY: the structure is plain data for which all zeroes is valid.
    let mut info: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: every pointer is valid for the call; the command line is
    // mutable and NUL-terminated; only the listed handles are inherited.
    let created = unsafe {
        CreateProcessW(
            application_name.as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            1,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_SUSPENDED,
            null(),
            null(),
            (&raw const startup.StartupInfo).cast(),
            &raw mut info,
        )
    };
    if created == 0 {
        return Err(Error::Failed(last_error(&format!(
            "starting {} in the {PROFILE} AppContainer",
            application.display()
        ))));
    }
    let process = OwnedHandle(info.hProcess);
    let thread = OwnedHandle(info.hThread);
    // SAFETY: both handles are valid.
    if unsafe { AssignProcessToJobObject(job.0, process.0) } == 0 {
        let error = last_error("AssignProcessToJobObject");
        // SAFETY: the process is suspended and owned by this function.
        unsafe { TerminateProcess(process.0, 1) };
        return Err(Error::Failed(error));
    }
    // SAFETY: the thread handle is valid and the thread is suspended.
    if unsafe { ResumeThread(thread.0) } == u32::MAX {
        return Err(Error::Failed(last_error("ResumeThread")));
    }
    // SAFETY: the process handle is valid.
    if unsafe { WaitForSingleObject(process.0, INFINITE) } != WAIT_OBJECT_0 {
        return Err(Error::Failed(last_error("waiting for the plugin")));
    }
    let mut code = 0;
    // SAFETY: the process handle is valid and has exited.
    if unsafe { GetExitCodeProcess(process.0, &raw mut code) } == 0 {
        return Err(Error::Failed(last_error("GetExitCodeProcess")));
    }
    drop(attributes);
    Ok(code)
}
