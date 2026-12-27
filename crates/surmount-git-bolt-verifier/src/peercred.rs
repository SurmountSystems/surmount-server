use std::ffi::CString;
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerCred {
    pub pid: i32,
    pub uid: u32,
    pub gid: u32,
}

pub fn peer_cred(stream: &UnixStream) -> io::Result<PeerCred> {
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: `ucred` matches Linux SO_PEERCRED; fd is a connected UnixStream.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut cred).cast(),
            &mut len,
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(PeerCred {
        pid: cred.pid,
        uid: cred.uid,
        gid: cred.gid,
    })
}

/// Resolve a login name with `getpwnam_r`.
pub fn uid_for_name(name: &str) -> Option<u32> {
    if name == "root" {
        return Some(0);
    }
    let cname = CString::new(name).ok()?;
    let mut pwd = MaybeUninit::<libc::passwd>::uninit();
    let mut buf = vec![0u8; 4096];
    let mut result = std::ptr::null_mut();
    let rc = unsafe {
        libc::getpwnam_r(
            cname.as_ptr(),
            pwd.as_mut_ptr(),
            buf.as_mut_ptr().cast(),
            buf.len(),
            &mut result,
        )
    };
    if rc != 0 || result.is_null() {
        return None;
    }
    // SAFETY: getpwnam_r wrote a passwd at `pwd` when `result` is non-null.
    Some(unsafe { pwd.assume_init_ref().pw_uid })
}

/// Root, Heartwood, and the verifier uid only.
pub fn verify_uids(heartwood: Option<u32>, verifier: Option<u32>) -> Vec<u32> {
    let mut uids = vec![0u32];
    if let Some(uid) = heartwood {
        if uid != 0 && !uids.contains(&uid) {
            uids.push(uid);
        }
    }
    if let Some(uid) = verifier {
        if uid != 0 && !uids.contains(&uid) {
            uids.push(uid);
        }
    }
    uids
}

pub fn uid_allowed(uid: u32, allowed: &[u32]) -> bool {
    allowed.contains(&uid)
}
