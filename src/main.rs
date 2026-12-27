#![windows_subsystem = "windows"]
mod settings;
use base64::{engine::general_purpose::STANDARD as B, Engine};
use std::{
    io::{BufRead, BufReader, Write},
    mem::zeroed,
    os::windows::process::CommandExt,
    process::{Child, ChildStdout, Command, Stdio},
    ptr::*,
    sync::mpsc::*,
    time::{Duration, Instant},
};
use windows::Win32::{System::Com::*, UI::Accessibility::*};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{
        DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*, Threading::CreateMutexW,
    },
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
unsafe fn selected(a: &IUIAutomation, x: i32, y: i32) -> Option<String> {
    if let Some(text) = classic(POINT { x, y }) {
        return Some(text);
    }
    let point = windows::Win32::Foundation::POINT { x, y };
    let mut elements = Vec::new();
    if let Ok(mut e) = a.ElementFromPoint(point) {
        for _ in 0..5 {
            elements.push(e.clone());
            if let Ok(parent) = a.ControlViewWalker().and_then(|r| r.GetParentElement(&e)) {
                e = parent
            } else {
                break;
            }
        }
    }
    if let Ok(f) = a.GetFocusedElement() {
        elements.push(f)
    }
    for e in elements {
        if e.CurrentIsPassword().ok()?.as_bool() {
            return None;
        }
        if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) {
            if let Ok(arr) = p.GetSelection() {
                if let Ok(r) = arr.GetElement(0) {
                    let text = r.GetText(30001).ok()?.to_string();
                    if !text.trim().is_empty() {
                        return Some(text);
                    }
                }
            }
        }
    }
    None
}
unsafe fn clipboard() -> Option<String> {
    if OpenClipboard(null_mut()) == 0 {
        return None;
    }
    let h = GetClipboardData(13);
    let p = GlobalLock(h) as *const u16;
    let q = if p.is_null() {
        None
    } else {
        let s = std::slice::from_raw_parts(p, (GlobalSize(h) / 2).min(30001));
        let text = String::from_utf16_lossy(s.split(|v| *v == 0).next()?);
        GlobalUnlock(h);
        Some(text)
    };
    CloseClipboard();
    q
}
struct Worker(Child, BufReader<ChildStdout>);
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Worker {
    fn new() -> Option<Self> {
        let dir = if cfg!(test) {
            std::path::PathBuf::from(std::env::var_os("SLOVO_TEST_DIR")?)
        } else {
            std::env::current_exe().ok()?.parent()?.to_owned()
        };
        let python = dir.join("runtime/python.exe");
        let mut c = Command::new(python)
            .arg("-I")
            .arg(dir.join("engine.py"))
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .ok()?;
        let reader = BufReader::new(c.stdout.take()?);
        Some(Self(c, reader))
    }
    fn translate(&mut self, q: &str, lang: &str) -> Option<(String, String)> {
        writeln!(self.0.stdin.as_mut()?, "{}:{}", lang, B.encode(q)).ok()?;
        let mut line = String::new();
        self.1.read_line(&mut line).ok()?;
        let (code, data) = line.trim().split_once(':')?;
        Some((code.into(), String::from_utf8(B.decode(data).ok()?).ok()?))
    }
}
type Job = (u64, i32, i32, Option<String>, usize);
const LANG: [&str; 5] = ["auto", "en", "de", "fr", "es"];
fn serve(rx: Receiver<Job>, tx: Sender<(u64, String, String)>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let a: Option<IUIAutomation> =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok();
        let mut engine = None;
        let mut last = Instant::now();
        let mut config = settings::config();
        loop {
            let now = settings::config();
            let idle = now
                .split_whitespace()
                .find_map(|s| s.parse::<u64>().ok())
                .unwrap_or(300);
            if config != now || last.elapsed().as_secs() >= idle {
                config = now;
                engine = None
            }
            let mut job = match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(j) => j,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(_) => break,
            };
            while let Ok(newer) = rx.try_recv() {
                job = newer
            }
            let (id, x, y, manual, lang) = job;
            let now = settings::config();
            if now != config {
                engine = None;
                config = now;
            }
            let lang = if settings::available(&config, lang) {
                lang
            } else {
                0
            };
            if !settings::dir().join("settings.txt").exists() {
                continue;
            }
            let q = match manual.or_else(|| a.as_ref().and_then(|a| selected(a, x, y))) {
                Some(s) => s,
                None => continue,
            };
            let q = q.trim();
            if q.is_empty()
                || !q.chars().any(char::is_alphabetic)
                || lang == 0 && q.chars().any(|c| ('А'..='я').contains(&c))
            {
                continue;
            }
            if q.chars().count() > 30000 {
                let _ = tx.send((id, "Slovo".into(), "Выделите до 30 000 символов.".into()));
                continue;
            }
            let _ = tx.send((id, "Slovo".into(), "Перевожу…".into()));
            if engine.is_none() {
                engine = Worker::new()
            }
            let res = engine.as_mut().and_then(|m| m.translate(q, LANG[lang]));
            last = Instant::now();
            let (label, text) = match res {
                Some((code, text)) if !text.is_empty() => {
                    (format!("{}  →  RU", code.to_uppercase()), text)
                }
                Some((code, _)) if code == "skip" => ("".into(), "".into()),
                _ => {
                    engine = None;
                    (
                        "Slovo".into(),
                        "Ошибка перевода. Проверьте файлы модели или выберите язык в меню.".into(),
                    )
                }
            };
            let _ = tx.send((id, label, text));
        }
    }
}
unsafe fn down(key: u16) -> bool {
    GetAsyncKeyState(key as i32) < 0
}
unsafe fn cursor() -> POINT {
    let mut p = zeroed();
    GetCursorPos(&mut p);
    p
}
unsafe fn menu(hwnd: HWND, lang: usize, paused: bool) -> i32 {
    let m = CreatePopupMenu();
    let config = settings::config();
    let lang = if settings::available(&config, lang) {
        lang
    } else {
        0
    };
    for (i, s) in [
        "Автоопределение",
        "Английский",
        "Немецкий",
        "Французский",
        "Испанский",
    ]
    .iter()
    .enumerate()
    {
        AppendMenuW(
            m,
            if !settings::available(&config, i) {
                MF_GRAYED
            } else if i == lang {
                MF_CHECKED
            } else {
                0
            },
            i + 1,
            w(s).as_ptr(),
        );
    }
    AppendMenuW(m, MF_SEPARATOR, 0, null());
    AppendMenuW(
        m,
        0,
        6,
        w(if paused {
            "Возобновить"
        } else {
            "Пауза"
        })
        .as_ptr(),
    );
    AppendMenuW(m, 0, 7, w("Перевести буфер    Ctrl+Alt+T").as_ptr());
    AppendMenuW(m, 0, 9, w("Настройки…").as_ptr());
    AppendMenuW(m, 0, 8, w("Выход").as_ptr());
    let p = cursor();
    SetForegroundWindow(hwnd);
    let v = TrackPopupMenu(
        m,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(m);
    v
}
unsafe extern "system" fn proc_(h: HWND, m: u32, a: usize, b: isize) -> isize {
    if m == WM_CTLCOLORSTATIC || m == WM_CTLCOLOREDIT {
        let key = GetWindowLongPtrW(b as HWND, GWLP_USERDATA);
        let fg = match key {
            1 | 3 => 0xc94455,
            2 | 4 => 0x886e63,
            _ => 0x392417,
        };
        let bg = if key == 3 { 0xffeff1 } else { 0xffffff };
        SetTextColor(a as HDC, fg);
        SetBkColor(a as HDC, bg);
        SetDCBrushColor(a as HDC, bg);
        return GetStockObject(DC_BRUSH) as isize;
    }
    if m == WM_SETCURSOR && matches!(GetWindowLongPtrW(a as HWND, GWLP_USERDATA), 3 | 4) {
        SetCursor(LoadCursorW(null_mut(), IDC_HAND));
        return 1;
    }
    if m == WM_CLOSE {
        PostQuitMessage(0);
        return 0;
    }
    DefWindowProcW(h, m, a, b)
}
fn main() {
    unsafe {
        if std::env::args().any(|a| a == "--settings") {
            settings::show();
            return;
        }
        let _mutex = CreateMutexW(null(), 0, w("Local\\SlovoDesktopV1").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            settings::open();
            return;
        }
        if !settings::dir().join("settings.txt").is_file() {
            settings::open()
        }
        SetProcessDPIAware();
        let instance = GetModuleHandleW(null());
        let cls = w("SlovoDesktop");
        let mut wc: WNDCLASSW = zeroed();
        wc.hInstance = instance;
        wc.lpszClassName = cls.as_ptr();
        wc.lpfnWndProc = Some(proc_);
        wc.hbrBackground = GetStockObject(WHITE_BRUSH) as _;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.style = CS_DROPSHADOW;
        RegisterClassW(&wc);
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            cls.as_ptr(),
            w("Slovo").as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN,
            0,
            0,
            410,
            160,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            return;
        }
        let child = |class: &str, s: &str, style: u32, x, y, width, height, size, weight| {
            let c = CreateWindowExW(
                0,
                w(class).as_ptr(),
                w(s).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                x,
                y,
                width,
                height,
                h,
                null_mut(),
                instance,
                null(),
            );
            let font = CreateFontW(
                -size,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                w("Segoe UI").as_ptr(),
            );
            SendMessageW(c, WM_SETFONT, font as usize, 1);
            c
        };

        let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(h) as i32;
        let px = |v: i32| (v * dpi + 48) / 96;
        let width = px(350);
        let label_control = |key, content: &str, x, y, width, height, size, weight, style| {
            let c = child(
                "STATIC",
                content,
                style,
                px(x),
                px(y),
                px(width),
                px(height),
                px(size),
                weight,
            );
            SetWindowLongPtrW(c, GWLP_USERDATA, key);
            c
        };
        label_control(1, "Слово", 17, 16, 54, 23, 15, 800, 0);
        let title = label_control(2, "", 74, 18, 165, 21, 12, 600, 0);
        let close = label_control(4, "×", 305, 10, 32, 32, 19, 500, 0x301);
        let copy_button = label_control(3, "Копировать", 17, 80, 100, 31, 13, 600, 0x301);
        SetWindowRgn(
            copy_button,
            CreateRoundRectRgn(0, 0, px(101), px(32), px(16), px(16)),
            1,
        );
        let body = child(
            "EDIT",
            "",
            (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32 | WS_VSCROLL,
            px(17),
            px(47),
            px(316),
            px(300),
            px(16),
            400,
        );
        SendMessageW(body, 0xd3, 3, 0);
        let dc = GetDC(body);
        let old = SelectObject(dc, SendMessageW(body, WM_GETFONT, 0, 0) as _);
        let mut metrics: TEXTMETRICW = zeroed();
        GetTextMetricsW(dc, &mut metrics);
        SelectObject(dc, old);
        ReleaseDC(body, dc);
        let line = metrics.tmHeight.max(px(19));
        let mut ni: NOTIFYICONDATAW = zeroed();
        ni.cbSize = size_of_val(&ni) as u32;
        ni.hWnd = h;
        ni.uID = 1;
        ni.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        ni.uCallbackMessage = WM_APP + 1;
        let mask = [0u8; 32];
        let mut pixels = [0xff5740c8u32; 256];
        for (y, row) in [126, 255, 192, 192, 126, 63, 3, 3, 255, 126]
            .iter()
            .enumerate()
        {
            for x in 0..8 {
                if row & (128 >> x) != 0 {
                    pixels[(y + 3) * 16 + x + 4] = 0xffffffff;
                }
            }
        }
        ni.hIcon = CreateIcon(instance, 16, 16, 1, 32, mask.as_ptr(), pixels.as_ptr() as _);
        let tip = w("Slovo · Перевод на русский");
        ni.szTip[..tip.len()].copy_from_slice(&tip);
        Shell_NotifyIconW(NIM_ADD, &ni);
        RegisterHotKey(h, 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 84);
        let (jobs, rx) = channel();
        let (tx, results) = channel();
        if std::env::args().any(|a| a == "--preview") {
            let _ = tx.send((
                0,
                "EN → RU".into(),
                "Сегодня прекрасный день, и я рад тебя видеть. Жизнь полна чудесных сюрпризов."
                    .into(),
            ));
        }
        std::thread::spawn(move || serve(rx, tx));
        let mut id = 0;
        let mut lang = 0;
        let mut pause = false;
        let mut pressed = false;
        let mut shift = false;
        let mut start = cursor();
        let mut pos = start;
        let mut clicked = Instant::now() - Duration::from_secs(2);
        let mut msg: MSG = zeroed();
        SetTimer(h, 1, 35, None);
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            let mut manual = msg.message == WM_HOTKEY;
            if msg.message == WM_APP + 1
                && [WM_LBUTTONUP, WM_RBUTTONUP].contains(&(msg.lParam as u32))
            {
                match menu(h, lang, pause) {
                    v @ 1..=5 => lang = v as usize - 1,
                    6 => {
                        pause = !pause;
                        id += 1;
                        ShowWindow(h, SW_HIDE);
                    }
                    7 => manual = true,
                    8 => break,
                    9 => settings::open(),
                    _ => {}
                }
            }
            if msg.message == WM_LBUTTONDOWN && msg.hwnd == copy_button {
                let status = if copy_translation(body) {
                    "Скопировано"
                } else {
                    "Повторить"
                };
                SetWindowTextW(copy_button, w(status).as_ptr());
                continue;
            }
            if msg.message == WM_LBUTTONDOWN && msg.hwnd == close {
                id += 1;
                ShowWindow(h, SW_HIDE);
                continue;
            }
            if manual {
                if let Some(q) = clipboard() {
                    id += 1;
                    pos = cursor();
                    let _ = jobs.send((id, pos.x, pos.y, Some(q), lang));
                }
            }
            if msg.message == WM_TIMER {
                let p = cursor();
                let l = down(VK_LBUTTON);
                let sh = down(VK_SHIFT);
                let outside = GetAncestor(WindowFromPoint(p), GA_ROOT) != h;
                let prefs = FindWindowW(w("SlovoPrefs").as_ptr(), null());
                if down(VK_ESCAPE) || l && !pressed && outside {
                    id += 1;
                    ShowWindow(h, SW_HIDE);
                }
                if l && !pressed {
                    start = p
                }
                if !pause
                    && (prefs.is_null() || GetForegroundWindow() != prefs)
                    && outside
                    && ((pressed
                        && !l
                        && ((p.x - start.x).abs() + (p.y - start.y).abs() > 3
                            || clicked.elapsed().as_millis() < 450))
                        || shift && !sh)
                {
                    id += 1;
                    pos = p;
                    let _ = jobs.send((id, p.x, p.y, None, lang));
                }
                if pressed && !l {
                    clicked = Instant::now()
                }
                pressed = l;
                shift = sh;
                while let Ok((seq, label, text)) = results.try_recv() {
                    if seq != id {
                        continue;
                    }
                    if text.is_empty() {
                        ShowWindow(h, SW_HIDE);
                        continue;
                    }
                    SetWindowTextW(
                        title,
                        w(if label == "Slovo" { "" } else { &label }).as_ptr(),
                    );
                    SetWindowTextW(body, w(&text).as_ptr());
                    SetWindowTextW(copy_button, w("Копировать").as_ptr());
                    ShowWindow(
                        copy_button,
                        if label.contains("→") {
                            SW_SHOWNA
                        } else {
                            SW_HIDE
                        },
                    );
                    let mut info: MONITORINFO = zeroed();
                    info.cbSize = size_of_val(&info) as u32;
                    GetMonitorInfoW(MonitorFromPoint(pos, MONITOR_DEFAULTTONEAREST), &mut info);
                    let r = info.rcWork;

                    let cap = ((r.bottom - r.top) / 2 - px(108))
                        .max(line * 2)
                        .min(px(360));
                    MoveWindow(body, px(17), px(47), px(316), cap, 0);
                    ShowScrollBar(body, SB_VERT, 0);
                    let count = SendMessageW(body, 0xba, 0, 0).max(1) as i32;
                    let bh = (count * line + px(3)).min(cap);
                    let height = px(47) + bh + px(if label.contains("→") { 60 } else { 18 });
                    MoveWindow(body, px(17), px(47), px(316), bh, 1);
                    ShowScrollBar(body, SB_VERT, (line * count > cap) as i32);
                    MoveWindow(copy_button, px(17), px(58) + bh, px(100), px(31), 1);
                    let x = (pos.x - px(80)).min(r.right - width - px(6)).max(r.left);
                    let y = if pos.y + height + px(20) < r.bottom {
                        pos.y + px(16)
                    } else {
                        pos.y - height - px(18)
                    };
                    SetWindowRgn(
                        h,
                        CreateRoundRectRgn(0, 0, width + 1, height + 1, px(32), px(32)),
                        1,
                    );
                    SetWindowPos(
                        h,
                        HWND_TOPMOST,
                        x,
                        y.max(r.top),
                        width,
                        height,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Shell_NotifyIconW(NIM_DELETE, &ni);
        UnregisterHotKey(h, 1);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Requires all four models and SLOVO_TEST_DIR"]
    fn local_translation() {
        let mut m = Worker::new().unwrap();
        for (q, lang, expect) in [
            ("Hello world", "en", "мир"),
            ("Guten Morgen, wie geht es dir?", "de", "утро"),
            ("Bonjour, comment allez-vous ?", "fr", "дела"),
            ("Hola, ¿cómo estás?", "es", "дела"),
        ] {
            let (code, answer) = m.translate(q, "auto").unwrap();
            assert_eq!(code, lang);
            assert!(answer.contains(expect), "{}", answer);
        }
    }
    #[test]
    fn read_windows_selection() {
        unsafe {
            let h = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                w("EDIT").as_ptr(),
                w("Hello world!").as_ptr(),
                WS_POPUP | WS_VISIBLE | (ES_MULTILINE | ES_NOHIDESEL) as u32,
                10,
                10,
                160,
                40,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            SendMessageW(h, 0xb1, 0, 5);
            let t = std::thread::spawn(|| {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let a: IUIAutomation =
                    CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
                selected(&a, 20, 20)
            });
            let mut msg = zeroed();
            while !t.is_finished() {
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) > 0 {
                    DispatchMessageW(&msg);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            SendMessageW(h, 0xcc, 42, 0);
            assert!(classic(POINT { x: 20, y: 20 }).is_none());
            DestroyWindow(h);
            assert_eq!(t.join().unwrap().as_deref(), Some("Hello"));
        }
    }
}

unsafe fn classic(p: POINT) -> Option<String> {
    let h = WindowFromPoint(p);
    let mut name = [0u16; 64];
    let len = GetClassNameW(h, name.as_mut_ptr(), 64);
    if !String::from_utf16_lossy(&name[..len as usize]).eq_ignore_ascii_case("edit") {
        return None;
    }
    if GetWindowLongW(h, GWL_STYLE) & ES_PASSWORD != 0 {
        return None;
    }
    let send = |msg, a, b| {
        let mut r = 0;
        if SendMessageTimeoutW(h, msg, a, b, SMTO_ABORTIFHUNG, 150, &mut r) == 0 {
            None
        } else {
            Some(r)
        }
    };
    if send(0xd2, 0, 0)? != 0 {
        return None;
    }
    let pair = send(0xb0, 0, 0)?;
    let (start, end) = (pair & 65535, (pair >> 16) & 65535);
    if start >= end || end == 65535 {
        return None;
    }
    let mut buffer = vec![0u16; end + 1];
    if send(WM_GETTEXT, end + 1, buffer.as_mut_ptr() as isize)? < end {
        return None;
    }
    Some(String::from_utf16_lossy(&buffer[start..end]))
}
unsafe fn copy_translation(body: HWND) -> bool {
    let before = GetClipboardSequenceNumber();
    select_translation(body);
    SendMessageW(body, WM_COPY, 0, 0);
    SendMessageW(body, 0xb1, 0, 0);
    before != GetClipboardSequenceNumber()
}

unsafe fn select_translation(body: HWND) {
    SendMessageW(body, 0xb1, 0, -1);
}
#[test]
fn select_all_translation() {
    unsafe {
        let text = "Привет, мир! Сегодня прекрасный день.";
        let edit = CreateWindowExW(
            WS_EX_NOACTIVATE,
            w("EDIT").as_ptr(),
            w(text).as_ptr(),
            WS_POPUP | (ES_READONLY | ES_MULTILINE) as u32,
            0,
            0,
            200,
            60,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        assert!(!edit.is_null());
        select_translation(edit);
        assert_eq!(
            SendMessageW(edit, 0xb0, 0, 0) as usize,
            text.encode_utf16().count() << 16
        );
        DestroyWindow(edit);
    }
}
extern "system" {
    fn ShowScrollBar(h: HWND, bar: i32, show: i32) -> i32;
}
