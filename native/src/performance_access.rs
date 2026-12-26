//! Optional, user-initiated Windows setup. Never run on launch or when flipping the HUD switch.
use super::*;
use windows_sys::Win32::{NetworkManagement::NetManagement::*, Security::*};
pub const ARG: &str = "--enable-game-frame-events";
struct Account {
    group: Vec<u16>,
    token_user: Vec<usize>,
}
impl Account {
    fn sid(&self) -> PSID {
        unsafe { (*self.token_user.as_ptr().cast::<TOKEN_USER>()).User.Sid }
    }
    fn shell() -> Option<Self> {
        unsafe {
            // Never accept a SID or group name from the caller. Use the local shell
            // in this session, even when UAC uses another administrator account.
            let mut pid = 0;
            let shell = GetShellWindow();
            if shell.is_null() || GetWindowThreadProcessId(shell, &mut pid) == 0 {
                return None;
            }
            let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if proc.is_null() {
                return None;
            }
            let mut token = null_mut();
            let ok = OpenProcessToken(proc, TOKEN_QUERY, &mut token);
            CloseHandle(proc);
            if ok == 0 {
                return None;
            }
            let mut token_user = vec![0usize; 64];
            let mut n = 0;
            let ok = GetTokenInformation(
                token,
                TokenUser,
                token_user.as_mut_ptr().cast(),
                size_of_val(token_user.as_slice()) as u32,
                &mut n,
            );
            CloseHandle(token);
            if ok == 0 {
                return None;
            }
            let mut sid = [0usize; 16];
            let mut len = size_of_val(&sid) as u32;
            if CreateWellKnownSid(
                WinBuiltinPerfLoggingUsersSid,
                null_mut(),
                sid.as_mut_ptr().cast(),
                &mut len,
            ) == 0
            {
                return None;
            }
            let mut group = vec![0u16; 256];
            let mut domain = [0u16; 256];
            let (mut g, mut d, mut kind) = (256, 256, 0);
            if LookupAccountSidW(
                null(),
                sid.as_mut_ptr().cast(),
                group.as_mut_ptr(),
                &mut g,
                domain.as_mut_ptr(),
                &mut d,
                &mut kind,
            ) == 0
                || kind != SidTypeAlias
            {
                return None;
            }
            let result = Self { group, token_user };
            if IsValidSid(result.sid()) == 0 {
                return None;
            }
            Some(result)
        }
    }
    fn member(&self) -> Option<bool> {
        unsafe {
            let mut data = null_mut();
            let (mut n, mut total) = (0, 0);
            let rc = NetLocalGroupGetMembers(
                null(),
                self.group.as_ptr(),
                0,
                &mut data,
                MAX_PREFERRED_LENGTH,
                &mut n,
                &mut total,
                null_mut(),
            );
            let mut found = false;
            if !data.is_null() {
                if rc == 0 {
                    for entry in std::slice::from_raw_parts(
                        data.cast::<LOCALGROUP_MEMBERS_INFO_0>(),
                        n as usize,
                    ) {
                        if EqualSid(self.sid(), entry.lgrmi0_sid) != 0 {
                            found = true;
                            break;
                        }
                    }
                }
                NetApiBufferFree(data.cast());
            }
            (rc == 0).then_some(found)
        }
    }
}
pub fn grant() -> i32 {
    let Some(account) = Account::shell() else {
        return 2;
    };
    if account.member() == Some(true) {
        return 0;
    }
    let entry = LOCALGROUP_MEMBERS_INFO_0 {
        lgrmi0_sid: account.sid(),
    };
    let rc = unsafe {
        NetLocalGroupAddMembers(
            null(),
            account.group.as_ptr(),
            0,
            (&entry as *const LOCALGROUP_MEMBERS_INFO_0).cast(),
            1,
        )
    };
    if rc == 0 || account.member() == Some(true) {
        0
    } else {
        3
    }
}
enum Outcome {
    Ready,
    Restart,
    Cancelled,
    Failed,
}
fn ask(h: HWND) -> Outcome {
    if trace::permitted() {
        return Outcome::Ready;
    }
    if preference("FrameAccessAdded", false) {
        return Outcome::Restart;
    }
    if Account::shell().is_some_and(|a| a.member() == Some(true)) {
        bridge::set("FrameAccessAdded", 1);
        return Outcome::Restart;
    }
    let Ok(exe) = env::current_exe() else {
        return Outcome::Failed;
    };
    let Some(file) = exe.to_str() else {
        return Outcome::Failed;
    };
    let name = wide(file);
    let arg = wide(ARG);
    let verb = wide("runas");
    unsafe {
        let mut request = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            hwnd: h,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpVerb: verb.as_ptr(),
            lpFile: name.as_ptr(),
            lpParameters: arg.as_ptr(),
            nShow: SW_SHOWNORMAL,
            ..Default::default()
        };
        if ShellExecuteExW(&mut request) == 0 || request.hProcess.is_null() {
            return if GetLastError() == ERROR_CANCELLED {
                Outcome::Cancelled
            } else {
                Outcome::Failed
            };
        }
        let mut exit = 1;
        let ok = WaitForSingleObject(request.hProcess, 6000) == WAIT_OBJECT_0
            && GetExitCodeProcess(request.hProcess, &mut exit) != 0
            && exit == 0;
        CloseHandle(request.hProcess);
        if ok {
            bridge::set("FrameAccessAdded", 1);
            Outcome::Restart
        } else {
            Outcome::Failed
        }
    }
}
pub fn setup(h: HWND, en: bool) -> &'static str {
    match (ask(h), en) {
        (Outcome::Ready, true) => {
            counter::retry_events();
            "Windows already allows game frame events."
        }
        (Outcome::Ready, false) => {
            counter::retry_events();
            "قياس أحداث الإطارات متاح بالفعل."
        }
        (Outcome::Restart, true) => "Permission saved. Windows applies it at next sign-in.",
        (Outcome::Restart, false) => "تم حفظ الإذن. يطبّقه ويندوز عند الدخول التالي.",
        (Outcome::Cancelled, true) => "Cancelled. Standard measurement stays available.",
        (Outcome::Cancelled, false) => "تم الإلغاء. يبقى القياس العادي متاحاً.",
        (Outcome::Failed, true) => "Access unavailable. Standard measurement stays available.",
        (Outcome::Failed, false) => "تعذّر تأكيد الإذن. يبقى القياس العادي متاحاً.",
    }
}
