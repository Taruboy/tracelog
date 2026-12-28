//! Raw Input 수신. 훅과 달리 입력 경로에 끼어들지 않으므로 처리가 늦어져도 커서가 끊기지 않는다.

use super::{keys, with};
use std::mem::MaybeUninit;
use tracelog_core::recorder::{Button, Scroll};
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::{
        Input::{
            GetRawInputBuffer, GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE,
            RAWINPUTHEADER, RAWKEYBOARD, RAWMOUSE, RID_INPUT, RIDEV_INPUTSINK, RIM_TYPEKEYBOARD,
            RIM_TYPEMOUSE, RegisterRawInputDevices,
        },
        WindowsAndMessaging::{
            CURSOR_SHOWING, CURSOR_SUPPRESSED, CURSORINFO, GetClipCursor, GetCursorInfo,
            GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_SWAPBUTTON,
        },
    },
};

const KEY_BREAK: u16 = 1;
const KEY_E0: u16 = 2;
const KEY_E1: u16 = 4;

/// 태블릿이나 원격 데스크톱처럼 움직인 양이 아니라 위치를 알려 주는 장치.
const MOVE_ABSOLUTE: u16 = 1;

const LEFT_DOWN: u16 = 0x0001;
const RIGHT_DOWN: u16 = 0x0004;
const MIDDLE_DOWN: u16 = 0x0010;
const WHEEL: u16 = 0x0400;
const HWHEEL: u16 = 0x0800;

pub fn register(hwnd: HWND) -> windows::core::Result<()> {
    // 일반 데스크톱 컨트롤 페이지(1)의 마우스(2)와 키보드(6)
    let device = |usage| RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: usage,
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: hwnd,
    };
    unsafe { RegisterRawInputDevices(&[device(2), device(6)], size_of::<RAWINPUTDEVICE>() as u32) }
}

pub fn on_raw_input(handle: HRAWINPUT) {
    let mut raw = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    let header = size_of::<RAWINPUTHEADER>() as u32;
    unsafe {
        let read = GetRawInputData(
            handle,
            RID_INPUT,
            Some(&raw mut raw as _),
            &mut size,
            header,
        );
        if read != u32::MAX {
            on_event(&raw);
        }
    }
}

/// 쌓인 입력을 메시지로 하나씩 받지 않고 한꺼번에 꺼내 처리한다. 처리한 것이 있으면 `true`.
pub fn drain() -> bool {
    const EVENTS: usize = 64;
    let mut buf = [const { MaybeUninit::<RAWINPUT>::zeroed() }; EVENTS];
    let header = size_of::<RAWINPUTHEADER>() as u32;
    let mut any = false;
    loop {
        let mut size = size_of_val(&buf) as u32;
        let count = unsafe { GetRawInputBuffer(Some(buf.as_mut_ptr().cast()), &mut size, header) };
        if count == 0 || count == u32::MAX {
            return any;
        }
        any = true;
        // 항목의 길이는 종류마다 다르고, 다음 항목은 8바이트 경계에서 시작한다.
        let mut offset = 0;
        for _ in 0..count {
            if offset + size_of::<RAWINPUTHEADER>() > size_of_val(&buf) {
                break;
            }
            let mut raw = RAWINPUT::default();
            unsafe {
                let entry = buf.as_ptr().cast::<u8>().add(offset);
                let len = (*entry.cast::<RAWINPUTHEADER>()).dwSize as usize;
                if len < size_of::<RAWINPUTHEADER>() || offset + len > size_of_val(&buf) {
                    break;
                }
                let copied = len.min(size_of::<RAWINPUT>());
                std::ptr::copy_nonoverlapping(entry, (&raw mut raw).cast(), copied);
                offset += len.next_multiple_of(8);
            }
            on_event(&raw);
        }
    }
}

fn on_event(raw: &RAWINPUT) {
    if raw.header.dwType == RIM_TYPEMOUSE.0 {
        on_mouse(unsafe { &raw.data.mouse });
    } else if raw.header.dwType == RIM_TYPEKEYBOARD.0 {
        on_key(unsafe { &raw.data.keyboard });
    }
}

fn on_key(k: &RAWKEYBOARD) {
    // Pause 키는 E1로 시작하는 코드 뒤에 한 번 더 온다.
    if k.Flags & KEY_E1 != 0 {
        return;
    }
    let e0 = k.Flags & KEY_E0 != 0;
    let Some(zone) = keys::zone(k.MakeCode, e0) else {
        return;
    };
    with(|s, now| {
        if s.keys
            .is_new_press(k.MakeCode, e0, k.Flags & KEY_BREAK != 0)
        {
            s.locked = false;
            s.rec.key(now, zone);
        }
    });
}

fn on_mouse(m: &RAWMOUSE) {
    let buttons = unsafe { m.Anonymous.Anonymous };
    let flags = buttons.usButtonFlags;
    let moved = m.lLastX != 0 || m.lLastY != 0;

    let relative = m.usFlags.0 & MOVE_ABSOLUTE == 0;

    with(|s, now| {
        if relative {
            s.moved.0 = s.moved.0.saturating_add(m.lLastX);
            s.moved.1 = s.moved.1.saturating_add(m.lLastY);
        }
        let acted = flags & (LEFT_DOWN | RIGHT_DOWN | MIDDLE_DOWN | WHEEL | HWHEEL) != 0;
        if !acted && !(moved && s.rec.move_due(now)) {
            return;
        }
        let Some(cursor) = cursor() else { return };
        // 잠금 화면의 입력은 여기까지 오지 않으므로, 입력이 왔다면 잠금이 풀린 것이다.
        s.locked = false;

        let (x, y) = match cursor.captured.filter(|_| relative) {
            Some((x, y)) => {
                let (dx, dy) = s.moved;
                if (dx, dy) != (0, 0) && s.rec.aim(now, dx, dy, x, y) {
                    s.moved = (0, 0);
                }
                (x, y)
            }
            None => {
                s.moved = (0, 0);
                if moved && !acted {
                    s.rec.mouse_move(now, cursor.x, cursor.y);
                }
                (cursor.x, cursor.y)
            }
        };
        let (left, right) = if flags & (LEFT_DOWN | RIGHT_DOWN) != 0 && buttons_swapped() {
            (Button::Right, Button::Left)
        } else {
            (Button::Left, Button::Right)
        };
        for (flag, button) in [
            (LEFT_DOWN, left),
            (RIGHT_DOWN, right),
            (MIDDLE_DOWN, Button::Middle),
        ] {
            if flags & flag != 0 {
                s.rec.click(now, button, x, y);
            }
        }
        let delta = buttons.usButtonData as i16;
        let (notches, forward, back) = if flags & WHEEL != 0 {
            (s.wheel.add(delta), Scroll::Up, Scroll::Down)
        } else if flags & HWHEEL != 0 {
            (s.hwheel.add(delta), Scroll::Right, Scroll::Left)
        } else {
            return;
        };
        for _ in 0..notches.unsigned_abs() {
            s.rec
                .scroll(now, if notches > 0 { forward } else { back }, x, y);
        }
    });
}

struct Cursor {
    x: i32,
    y: i32,
    /// 게임이 커서를 숨기고 창 안에 가둔 상태면 그 영역의 중심. 이때 커서 위치는 의미가 없다.
    captured: Option<(i32, i32)>,
}

/// 보안 데스크톱이 떠 있으면 실패한다.
fn cursor() -> Option<Cursor> {
    let mut info = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetCursorInfo(&mut info) }.ok()?;
    let showing = info.flags.0 & CURSOR_SHOWING.0 != 0 && !info.hCursor.is_invalid();
    // 터치나 펜을 쓰는 동안 Windows가 숨긴 것은 게임과 상관없다.
    let hidden = !showing && info.flags.0 & CURSOR_SUPPRESSED.0 == 0;
    Some(Cursor {
        x: info.ptScreenPos.x,
        y: info.ptScreenPos.y,
        captured: hidden.then(confined_to).flatten(),
    })
}

/// 커서가 화면 전체보다 좁은 영역에 갇혀 있으면 그 중심. 자체 커서를 그리느라 숨기기만 하는
/// 그림 프로그램은 가두지 않으므로 여기서 걸러진다.
fn confined_to() -> Option<(i32, i32)> {
    let mut r = RECT::default();
    unsafe { GetClipCursor(&mut r) }.ok()?;
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let full = unsafe {
        (
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    (w < full.0 || h < full.1).then_some((r.left + w / 2, r.top + h / 2))
}

/// Raw Input은 물리 버튼을 알려 주므로 왼손잡이 설정을 직접 반영한다.
fn buttons_swapped() -> bool {
    unsafe { GetSystemMetrics(SM_SWAPBUTTON) != 0 }
}
