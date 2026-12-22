//! Shared native dark dialog controls. Stock brushes are owned by Windows.
use std::ptr::{null, without_provenance};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
};
const BG: u32 = 0x111215;
const FIELD: u32 = 0x24272d;
const FG: u32 = 0xf1f4f8;
const ACCENT: u32 = 0x99d4fc;
fn rgb(c: u32) -> u32 {
    ((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255)
}
pub unsafe fn init(h: HWND) {
    unsafe {
        let dark = 1i32;
        DwmSetWindowAttribute(h, 20, (&dark as *const i32).cast(), 4);
        for (kind, size) in [(0, 16), (1, 32)] {
            let size = (size * GetDpiForWindow(h) as i32 + 48) / 96;
            let icon = LoadImageW(
                GetModuleHandleW(null()),
                without_provenance(1),
                IMAGE_ICON,
                size,
                size,
                LR_SHARED,
            );
            if !icon.is_null() {
                SendMessageW(h, WM_SETICON, kind, icon as isize);
            }
        }
    }
}
pub(crate) fn fill(dc: HDC, r: RECT, rad: i32, color: u32) {
    unsafe {
        let b = GetStockObject(DC_BRUSH);
        SetDCBrushColor(dc, rgb(color));
        let old = SelectObject(dc, b);
        let pen = SelectObject(dc, GetStockObject(NULL_PEN));
        RoundRect(dc, r.left, r.top, r.right + 1, r.bottom + 1, rad, rad);
        SelectObject(dc, pen);
        SelectObject(dc, old);
    }
}
pub unsafe fn paint(
    h: HWND,
    msg: u32,
    w: usize,
    l: isize,
    primary: i32,
    invalid: bool,
) -> Option<isize> {
    unsafe {
        match msg {
            WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                let dc = w as HDC;
                let id = if msg == WM_CTLCOLORDLG {
                    0
                } else {
                    GetDlgCtrlID(l as HWND)
                };
                let bg = if msg == WM_CTLCOLOREDIT
                    || msg == WM_CTLCOLORLISTBOX
                    || matches!(id, 101..=104 | 202)
                {
                    FIELD
                } else {
                    BG
                };
                let ink = match id {
                    203 if invalid => 0xff9a9f,
                    203 | 121 | 131..=135 => 0xb3bdca,
                    11 | 122 => ACCENT,
                    _ => FG,
                };
                SetTextColor(dc, rgb(ink));
                SetBkColor(dc, rgb(bg));
                SetDCBrushColor(dc, rgb(bg));
                Some(GetStockObject(DC_BRUSH) as isize)
            }
            WM_ERASEBKGND => {
                let dc = w as HDC;
                let mut r = RECT::default();
                GetClientRect(h, &mut r);
                fill(dc, r, 0, BG);
                for id in [101, 102, 103, 104, 202] {
                    let edit = GetDlgItem(h, id);
                    if !edit.is_null() {
                        GetWindowRect(edit, &mut r);
                        MapWindowPoints(std::ptr::null_mut(), h, (&mut r as *mut RECT).cast(), 2);
                        let d =
                            (GetDpiForWindow(h) as i32 * if id == 202 { 8 } else { 7 } + 48) / 96;
                        r.left -= d;
                        r.right += d;
                        r.top -= d;
                        r.bottom += d;
                        fill(
                            dc,
                            r,
                            2 * d,
                            if invalid {
                                0xd46c72
                            } else if id == 202 {
                                0x536575
                            } else {
                                0x3b414a
                            },
                        );
                        InflateRect(&mut r, -1, -1);
                        fill(dc, r, 2 * d, FIELD);
                    }
                }
                Some(1)
            }
            WM_DRAWITEM if l != 0 => {
                let b = &*(l as *const DRAWITEMSTRUCT);
                if b.CtlType == ODT_STATIC && b.CtlID == 204 {
                    let r = b.rcItem;
                    let w = r.right - r.left;
                    let h = r.bottom - r.top;
                    let size = w.min(h) * 4 / 5;
                    fill(b.hDC, r, 0, BG);
                    fill(b.hDC, r, size / 2, 0x404851);
                    let ico = LoadImageW(
                        GetModuleHandleW(null()),
                        without_provenance(1),
                        IMAGE_ICON,
                        size,
                        size,
                        LR_SHARED,
                    );
                    if !ico.is_null() {
                        DrawIconEx(
                            b.hDC,
                            (w - size) / 2,
                            (h - size) / 2,
                            ico,
                            size,
                            size,
                            0,
                            std::ptr::null_mut(),
                            DI_NORMAL,
                        );
                    }
                    return Some(1);
                }
                if b.CtlType != ODT_BUTTON {
                    return None;
                }
                let dc = b.hDC;
                let select = b.itemState & ODS_SELECTED != 0;
                let disabled = b.itemState & ODS_DISABLED != 0;
                let focus = b.itemState & ODS_FOCUS != 0;
                let pri = b.CtlID == primary as u32;
                let color = if disabled {
                    0x24272c
                } else if pri {
                    if select { 0x79b8ea } else { ACCENT }
                } else if select {
                    0x3e4552
                } else {
                    0x292d34
                };
                let fg = if disabled {
                    0x828997
                } else if b.CtlID == 113 {
                    0xffadb1
                } else if pri {
                    BG
                } else {
                    FG
                };
                let mut rc = b.rcItem;
                let round = (GetDpiForWindow(h) as i32 * 16 + 48) / 96;
                fill(dc, rc, 0, BG);
                if focus {
                    fill(dc, rc, round, 0xe8f4ff);
                    InflateRect(&mut rc, -2, -2);
                }
                fill(dc, rc, round, color);
                let mut label = [0u16; 128];
                let count = GetWindowTextW(b.hwndItem, label.as_mut_ptr(), 128);
                let font = SendMessageW(b.hwndItem, WM_GETFONT, 0, 0);
                let old = SelectObject(dc, font as HGDIOBJ);
                SetTextColor(dc, rgb(fg));
                SetBkMode(dc, TRANSPARENT as i32);
                DrawTextW(
                    dc,
                    label.as_ptr(),
                    count,
                    &mut rc,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                SelectObject(dc, old);
                Some(1)
            }
            _ => None,
        }
    }
}
