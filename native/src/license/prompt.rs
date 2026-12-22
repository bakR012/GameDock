use super::{Fail, Result, activate, wide};
use std::{
    cell::RefCell,
    ptr::null,
    sync::mpsc::{self, Receiver},
};
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::HiDpi::GetDpiForWindow,
    UI::{
        Controls::{EM_SETLIMITTEXT, EM_SETSEL},
        Input::KeyboardAndMouse::EnableWindow,
        WindowsAndMessaging::*,
    },
};
use zeroize::Zeroizing;

#[derive(Default)]
struct State {
    english: bool,
    title: HFONT,
    pending: Option<Receiver<Result<u32>>>,
    probe: bool,
}
thread_local! {static ERROR:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};static STATE:RefCell<State>=RefCell::new(State::default());}
impl State {
    fn t(&self, a: &'static str, b: &'static str) -> &'static str {
        if self.english { a } else { b }
    }
    fn reason(&self, error: Fail) -> &'static str {
        match error {
            Fail::Invalid => self.t(
                "Check your key and try again.",
                "تحقّق من المفتاح وحاول مجدداً.",
            ),
            Fail::Key => self.t(
                "Windows could not access your private key. Use your original Windows account.",
                "تعذّر الوصول إلى مفتاح ويندوز. استخدم حساب ويندوز الأصلي.",
            ),
            Fail::Network => self.t(
                "Could not reach the activation service. Check your connection and retry.",
                "تعذّر الاتصال بخدمة التفعيل. تحقّق من الإنترنت وأعد المحاولة.",
            ),
            Fail::Denied => self.t(
                "Activation denied. Check with the person who provided the key.",
                "تعذّر التفعيل. راجع الشخص الذي أعطاك المفتاح.",
            ),
            Fail::Expired => self.t(
                "This key or its period of use has expired. Check your system clock.",
                "انتهت صلاحية المفتاح أو مدة الاستخدام. تحقّق من ساعة الجهاز.",
            ),
            Fail::Taken => self.t(
                "All activations are in use. Try the original Windows account on the same PC.",
                "استُخدمت كل التفعيلات. جرّب حساب ويندوز الأصلي على نفس الجهاز.",
            ),
            Fail::Owned => self.t(
                "You already own these themes. No new activation was used.",
                "تملك هذه المظاهر مسبقاً. لم يتم استهلاك تفعيل جديد.",
            ),
            Fail::Limit => self.t(
                "Too many attempts. Wait one minute and try again.",
                "محاولات كثيرة. انتظر دقيقة وحاول مجدداً.",
            ),
            Fail::Receipt => self.t(
                "GameDock could not verify this theme. Nothing was installed.",
                "تعذّر التحقّق من المظهر. لم يتم تثبيت أي ملف.",
            ),
            Fail::Save => self.t(
                "Could not save the licence. Check free space and retry on this PC.",
                "تعذّر حفظ الرخصة. تحقّق من المساحة المتوفرة وأعد المحاولة على نفس الجهاز.",
            ),
        }
    }
}
fn label(h: HWND, id: i32, value: &str) {
    unsafe {
        SetDlgItemTextW(h, id, wide(value).as_ptr());
    }
}
fn error_state(h: HWND, error: bool) {
    ERROR.set(error);
    unsafe {
        InvalidateRect(h, null(), 1);
    }
}
fn busy(h: HWND, b: bool) {
    unsafe {
        for id in [1, 2, 202] {
            EnableWindow(GetDlgItem(h, id), (!b) as i32);
        }
    }
}
unsafe extern "system" fn dialog(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    if let Some(value) = unsafe { crate::dialog_style::paint(h, msg, w, l, 1, ERROR.get()) } {
        return value;
    }
    if !matches!(msg, WM_INITDIALOG | WM_COMMAND | WM_CLOSE | WM_TIMER) {
        return 0;
    }
    STATE.with(|state|{
 let Ok(mut s)=state.try_borrow_mut()else{return 0};
 unsafe{
 match msg{
 WM_INITDIALOG=>{
 crate::dialog_style::init(h);
 SetWindowTextW(h,wide(s.t("GameDock   /   Activate key","GameDock   /   تفعيل مفتاح")).as_ptr());
 s.title=CreateFontW(-(GetDpiForWindow(h) as i32*19/96),0,0,0,600,0,0,0,1,0,0,5,0,wide("Segoe UI").as_ptr());
 if !s.title.is_null(){SendDlgItemMessageW(h,201,WM_SETFONT,s.title as usize,1);}
 label(h,201,s.t("Paste your theme key","ألصق مفتاح المظهر"));
 label(h,203,s.t("Activation links the theme to this Windows account on this PC. An internet connection is required once.","يرتبط المظهر بحساب ويندوز الحالي على هذا الجهاز. يلزم الاتصال بالإنترنت وقت التفعيل فقط."));
 label(h,1,s.t("Activate","تفعيل"));label(h,2,s.t("Cancel","إلغاء"));
 SendDlgItemMessageW(h,202,EM_SETLIMITTEXT,64,0);
 if s.probe{PostMessageW(h,WM_TIMER,99,0);}
 }
 WM_COMMAND if w&65535==202 && (w>>16)==0x300 && ERROR.get()=>{error_state(h,false);label(h,203,s.t("Activation links this theme to your current Windows account.","يرتبط المظهر بحساب ويندوز الحالي."));}
 WM_COMMAND if w&65535==1&&s.pending.is_none()=>{
 let mut buf=Zeroizing::new([0u16;65]);
 let n=GetDlgItemTextW(h,202,buf.as_mut_ptr(),65);
 let code=Zeroizing::new(String::from_utf16_lossy(&buf[..n as usize]));
 if super::parse_code(&code).is_err(){error_state(h,true);label(h,203,s.reason(Fail::Invalid));return 1}
 error_state(h,false);busy(h,true);label(h,203,s.t("Verifying and installing your theme…","جارٍ التحقّق من المفتاح وتثبيت المظهر…"));
 let (tx,rx)=mpsc::channel();s.pending=Some(rx);
 std::thread::spawn(move||{let _=tx.send(activate(&code));});
 SetTimer(h,1,100,None);
 }
 WM_TIMER if w==99&&s.probe=>{
 let ok=![1,2,201,202,203,204].iter().any(|id|GetDlgItem(h,*id).is_null()) && crate::panel::check_prompt(h,s.english);
 if ok { PostMessageW(h,WM_COMMAND,1,0);PostMessageW(h,WM_TIMER,98,0); }else{EndDialog(h,0);}
 }
 WM_TIMER if w==98&&s.probe=>{
 EndDialog(h,if ERROR.get() && s.pending.is_none(){5}else{0});
 }
 WM_TIMER=>{if let Some(rx)=&s.pending&&let Ok(out)=rx.try_recv(){
 KillTimer(h,1);s.pending=None;
 match out{
 Ok(id)=>{label(h,202,"");EndDialog(h,id as isize);}
 Err(e)=>{error_state(h,true);busy(h,false);label(h,203,s.reason(e));SendDlgItemMessageW(h,202,EM_SETSEL,0,-1);}
 }
 }}
 WM_CLOSE|WM_COMMAND if (msg==WM_CLOSE||w&65535==2)&&s.pending.is_none()=>{EndDialog(h,0);}
 _=>return 0,
 }1
 }
 })
}
fn run(h: HWND, en: bool, probe: bool) -> isize {
    ERROR.set(false);
    STATE.set(State {
        title: std::ptr::null_mut(),
        english: en,
        pending: None,
        probe,
    });
    unsafe {
        let result = DialogBoxParamW(
            GetModuleHandleW(null()),
            201 as *const u16,
            h,
            Some(dialog),
            0,
        );
        let font = STATE.take().title;
        if !font.is_null() {
            DeleteObject(font);
        }
        result
    }
}
pub fn show(h: HWND, en: bool) -> Option<u32> {
    match run(h, en, false) {
        id @ (1 | 2) => Some(id as u32),
        _ => None,
    }
}
pub fn check() -> bool {
    [true, false]
        .into_iter()
        .all(|en| run(std::ptr::null_mut(), en, true) == 5)
}
