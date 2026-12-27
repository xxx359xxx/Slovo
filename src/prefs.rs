use super::*;
const W: i32 = 880;
const H: i32 = 610;
const SIZES: [u64; 5] = [195746693, 124973525, 150512831, 66585033, 285208831];
const LANGS: [&str; 5] = [
    "Стандартная",
    "Компактная",
    "Немецкий",
    "Французский",
    "Испанский",
];
struct Panel {
    scale: f32,
    dark: bool,
    page: i32,
    hover: i32,
    focus: i32,
    active: [bool; 5],
    local: [bool; 5],
    auto: bool,
    delay: usize,
    status: String,
    busy: bool,
    progress: f32,
    targets: Vec<(i32, RECT)>,
}
fn rgb(v: u32) -> u32 {
    (v & 255) << 16 | v & 0xff00 | v >> 16
}
struct Canvas {
    d: HDC,
    k: f32,
}
impl Canvas {
    fn p(&self, v: i32) -> i32 {
        (v as f32 * self.k).round() as i32
    }
    fn rect(&self, x: i32, y: i32, b: i32, h: i32) -> RECT {
        RECT {
            left: self.p(x),
            top: self.p(y),
            right: self.p(x + b),
            bottom: self.p(y + h),
        }
    }
    unsafe fn box_(&self, x: i32, y: i32, b: i32, h: i32, r: i32, color: u32) {
        let rc = self.rect(x, y, b, h);
        let brush = CreateSolidBrush(rgb(color));
        let prev = SelectObject(self.d, brush);
        let pen = SelectObject(self.d, GetStockObject(NULL_PEN));
        RoundRect(
            self.d,
            rc.left,
            rc.top,
            rc.right + 1,
            rc.bottom + 1,
            self.p(r * 2),
            self.p(r * 2),
        );
        SelectObject(self.d, pen);
        SelectObject(self.d, prev);
        DeleteObject(brush);
    }
    unsafe fn text(
        &self,
        s: &str,
        x: i32,
        y: i32,
        b: i32,
        h: i32,
        size: i32,
        weight: i32,
        color: u32,
        center: bool,
    ) {
        let icon = s.starts_with('@');
        let font = CreateFontW(
            -self.p(size),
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
            w(if icon {
                "Segoe MDL2 Assets"
            } else {
                "Segoe UI"
            })
            .as_ptr(),
        );
        let old = SelectObject(self.d, font);
        SetBkMode(self.d, 1);
        SetTextColor(self.d, rgb(color));
        let mut t = w(s.trim_start_matches('@'));
        let mut rc = self.rect(x, y, b, h);
        DrawTextW(
            self.d,
            t.as_mut_ptr(),
            -1,
            &mut rc,
            DT_VCENTER
                | DT_SINGLELINE
                | DT_NOPREFIX
                | DT_END_ELLIPSIS
                | if center { DT_CENTER } else { 0 },
        );
        SelectObject(self.d, old);
        DeleteObject(font);
    }
}
impl Panel {
    fn hit(&self, x: i32, y: i32) -> i32 {
        self.targets
            .iter()
            .rev()
            .find(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            .map(|t| t.0)
            .unwrap_or(0)
    }
    fn need(&self) -> u64 {
        (0..5)
            .filter(|&i| self.active[i] && !self.local[i])
            .map(|i| SIZES[i])
            .sum()
    }
    unsafe fn paint(&mut self, c: Canvas) {
        let (bg, side, card, ink, muted, edge, accent, tint, green, soft, off) = if self.dark {
            (
                0x181921, 0x20212c, 0x242633, 0xf5f6ff, 0xb0b3cc, 0x36394b, 0xb3a2ff, 0x393353,
                0x6cdbb0, 0x303343, 0x565a72,
            )
        } else {
            (
                0xf6f7fb, 0xffffff, 0xffffff, 0x191c34, 0x646b84, 0xe3e5ef, 0x5940d8, 0xeeeaff,
                0x10805c, 0xf0f2f8, 0xc8ccdc,
            )
        };
        let primary = 0x6246df;
        let white = 0xffffff;
        self.targets.clear();
        macro_rules! target {
            ($id:expr,$x:expr,$y:expr,$b:expr,$h:expr) => {{
                self.targets.push(($id, c.rect($x, $y, $b, $h)));
                self.hover == $id
            }};
        }
        macro_rules! txt {
            ($s:expr,$x:expr,$y:expr,$b:expr,$h:expr,$size:expr,$weight:expr,$fg:expr) => {
                c.text($s, $x, $y, $b, $h, $size, $weight, $fg, false)
            };
        }
        macro_rules! mid {
            ($s:expr,$x:expr,$y:expr,$b:expr,$h:expr,$size:expr,$weight:expr,$fg:expr) => {
                c.text($s, $x, $y, $b, $h, $size, $weight, $fg, true)
            };
        }
        let switch = |x, y, on: bool| {
            c.box_(x, y, 40, 23, 12, if on { primary } else { off });
            c.box_(x + if on { 20 } else { 3 }, y + 3, 17, 17, 9, white);
        };
        c.box_(0, 0, W, H, 0, bg);
        c.box_(0, 0, 211, H, 0, side);
        c.box_(210, 0, 1, H, 0, edge);
        c.box_(23, 26, 38, 38, 11, primary);
        mid!("S", 23, 24, 38, 39, 25, 800, white);
        txt!("Слово", 73, 23, 127, 42, 25, 750, ink);
        txt!("НАСТРОЙКИ", 25, 94, 155, 20, 11, 700, muted);
        for (i, (icon, name)) in [("@", "Языки"), ("@", "Основные"), ("@", "Пакеты")]
            .iter()
            .enumerate()
        {
            let y = 126 + i as i32 * 49;
            let sel = self.page == i as i32;
            let hover = target!(i as i32 + 1, 14, y, 182, 43);
            if sel || hover {
                c.box_(14, y, 182, 43, 10, if sel { tint } else { soft })
            }
            mid!(
                icon,
                22,
                y,
                37,
                43,
                17,
                400,
                if sel { accent } else { muted }
            );
            txt!(
                name,
                63,
                y,
                125,
                43,
                15,
                600,
                if sel { accent } else { ink }
            );
        }
        let hover = target!(5, 14, 479, 182, 42);
        if hover {
            c.box_(14, 479, 182, 42, 10, soft)
        }
        mid!(
            if self.dark { "@" } else { "@" },
            22,
            479,
            37,
            42,
            17,
            400,
            muted
        );
        txt!(
            if self.dark {
                "Светлая тема"
            } else {
                "Тёмная тема"
            },
            63,
            479,
            130,
            42,
            14,
            500,
            ink
        );
        c.box_(22, 535, 166, 1, 0, edge);
        c.box_(26, 565, 8, 8, 4, green);
        txt!("Локально", 43, 550, 86, 36, 13, 600, muted);
        txt!(env!("CARGO_PKG_VERSION"), 144, 550, 52, 36, 13, 400, muted);
        let pg = self.page as usize;
        txt!(
            ["Языки перевода", "Основные", "Пакеты моделей"][pg],
            244,
            23,
            592,
            42,
            28,
            700,
            ink
        );
        txt!(
            [
                "Выберите языки для автоматического перевода на русский.",
                "Настройте запуск и использование памяти.",
                "Здесь можно скачать архив по ссылке или удалить неактивный пакет."
            ][pg],
            245,
            66,
            610,
            23,
            15,
            400,
            muted
        );
        let tile = |x, y, b, h, sel: bool, hover: bool| {
            let n = if sel { 2 } else { 1 };
            c.box_(x, y, b, h, 15, if sel || hover { accent } else { edge });
            c.box_(x + n, y + n, b - 2 * n, h - 2 * n, 15 - n, card);
        };
        match self.page {
            0 => {
                txt!("Английский → русский", 245, 106, 440, 26, 17, 650, ink);
                for i in 0..2 {
                    let x = 245 + i as i32 * 306;
                    let sel = self.active[i];
                    let hover = target!(10 + i as i32, x, 144, 295, 108);
                    tile(x, 144, 295, 108, sel, hover);
                    txt!(LANGS[i], x + 17, 155, 209, 27, 17, 650, ink);
                    c.box_(x + 254, 161, 19, 19, 10, if sel { primary } else { off });
                    c.box_(x + 256, 163, 15, 15, 8, card);
                    if sel {
                        c.box_(x + 259, 166, 9, 9, 5, primary)
                    }
                    txt!(
                        if i == 0 {
                            "Argos 1.9   ·   187 МиБ"
                        } else {
                            "Argos 1.7   ·   119 МиБ"
                        },
                        x + 17,
                        183,
                        247,
                        24,
                        14,
                        400,
                        muted
                    );
                    txt!(
                        if self.local[i] {
                            "✓  Установлена"
                        } else {
                            "Доступна для загрузки"
                        },
                        x + 17,
                        211,
                        255,
                        25,
                        13,
                        600,
                        if self.local[i] { green } else { muted }
                    );
                }
                txt!("Другие языки", 245, 270, 400, 27, 17, 650, ink);
                txt!(
                    "Перевод через английский",
                    656,
                    270,
                    196,
                    27,
                    14,
                    400,
                    muted
                );
                tile(245, 310, 601, 201, false, false);
                for i in 2..5 {
                    let y = 311 + (i - 2) as i32 * 66;
                    let on = self.active[i];
                    let hover = target!(10 + i as i32, 246, y, 599, 66);
                    if hover {
                        c.box_(250, y + 3, 591, 60, 10, soft)
                    }
                    if i > 2 {
                        c.box_(262, y, 562, 1, 0, edge)
                    }
                    let shades = if self.dark {
                        [
                            (0x443625, 0xffcb76),
                            (0x253958, 0x97baff),
                            (0x482c3e, 0xff9fae),
                        ]
                    } else {
                        [
                            (0xfff2d8, 0x98601b),
                            (0xe6efff, 0x2559b8),
                            (0xffe9ee, 0xbb315c),
                        ]
                    };
                    let (a, b) = shades[i - 2];
                    c.box_(263, y + 14, 39, 39, 11, a);
                    mid!(["DE", "FR", "ES"][i - 2], 263, y + 14, 39, 39, 14, 700, b);
                    txt!(LANGS[i], 316, y + 9, 230, 25, 16, 600, ink);
                    txt!(
                        &format!(
                            "{}   ·   {} МиБ",
                            if self.local[i] {
                                "Установлен"
                            } else {
                                "Для загрузки"
                            },
                            [144, 64, 272][i - 2]
                        ),
                        316,
                        y + 33,
                        325,
                        21,
                        13,
                        400,
                        muted
                    );
                    switch(785, y + 22, on);
                }
            }
            1 => {
                tile(245, 120, 601, 94, false, false);
                let _ = target!(55, 245, 120, 601, 94);
                txt!("Автозапуск", 266, 134, 480, 29, 18, 650, ink);
                txt!(
                    "Открывать Слово в трее при входе в Windows",
                    266,
                    166,
                    495,
                    24,
                    15,
                    400,
                    muted
                );
                switch(785, 156, self.auto);
                tile(245, 231, 601, 147, false, false);
                txt!("Выгрузка из памяти", 266, 245, 480, 29, 18, 650, ink);
                txt!(
                    "Через сколько минут без перевода остановить движок?",
                    266,
                    276,
                    550,
                    23,
                    15,
                    400,
                    muted
                );
                for j in 0..3 {
                    let x = 266 + j as i32 * 188;
                    let hv = target!(60 + j as i32, x, 315, 178, 42);
                    let sel = j == self.delay;
                    c.box_(
                        x,
                        315,
                        178,
                        42,
                        10,
                        if sel {
                            primary
                        } else if hv {
                            tint
                        } else {
                            soft
                        },
                    );
                    mid!(
                        ["1 минута", "5 минут", "15 минут"][j],
                        x,
                        315,
                        178,
                        42,
                        15,
                        600,
                        if sel { white } else { ink }
                    );
                }
                txt!("Быстрый перевод", 245, 409, 400, 27, 17, 650, ink);
                txt!(
                    "Выделите текст или скопируйте его и нажмите Ctrl + Alt + T.",
                    245,
                    445,
                    594,
                    25,
                    15,
                    400,
                    muted
                );
                txt!(
                    "Esc закрывает карточку с переводом.",
                    245,
                    474,
                    594,
                    25,
                    15,
                    400,
                    muted
                );
            }
            _ => {
                tile(245, 112, 601, 373, false, false);
                for i in 0..5 {
                    let y = 114 + i as i32 * 74;
                    if i > 0 {
                        c.box_(264, y, 560, 1, 0, edge)
                    }
                    txt!(
                        [
                            "Английский  ·  1.9",
                            "Английский  ·  1.7",
                            "Немецкий",
                            "Французский",
                            "Испанский"
                        ][i],
                        266,
                        y + 10,
                        290,
                        27,
                        16,
                        600,
                        ink
                    );
                    txt!(
                        &format!(
                            "{}   ·   {} МиБ",
                            if self.local[i] {
                                "Установлен"
                            } else {
                                "Не установлен"
                            },
                            [187, 119, 144, 64, 272][i]
                        ),
                        266,
                        y + 38,
                        280,
                        23,
                        14,
                        400,
                        muted
                    );
                    let hv = target!(30 + i as i32, 574, y + 18, 131, 38);
                    c.box_(574, y + 18, 131, 38, 10, if hv { soft } else { tint });
                    mid!("Скачать ↗", 574, y + 18, 131, 38, 14, 600, accent);
                    if self.local[i] && !self.active[i] {
                        let hv = target!(40 + i as i32, 712, y + 18, 112, 38);
                        if hv {
                            c.box_(712, y + 18, 112, 38, 9, soft)
                        }
                        mid!(
                            "Удалить",
                            712,
                            y + 18,
                            112,
                            38,
                            14,
                            600,
                            if self.dark { 0xff9999 } else { 0xbb3855 }
                        )
                    } else {
                        mid!(
                            if self.active[i] {
                                "Выбран"
                            } else {
                                "—"
                            },
                            712,
                            y + 18,
                            112,
                            38,
                            14,
                            500,
                            muted
                        )
                    }
                }
                txt!(
                    "Для установки выберите языки и сохраните изменения.",
                    245,
                    492,
                    602,
                    26,
                    14,
                    400,
                    muted
                );
            }
        }
        c.box_(211, 535, 669, 1, 0, edge);
        let mb = (self.need() + 524288) / 1048576;
        let hover = target!(70, 640, 551, 206, 43);
        c.box_(
            640,
            551,
            206,
            43,
            11,
            if self.busy {
                off
            } else if hover {
                0x5034c6
            } else {
                primary
            },
        );
        mid!(
            if self.busy {
                "Подготовка…"
            } else if mb > 0 {
                "Скачать и сохранить"
            } else {
                "Сохранить"
            },
            640,
            551,
            206,
            43,
            15,
            600,
            white
        );
        if self.busy {
            c.box_(245, 586, 355, 5, 2, off);
            c.box_(245, 586, (355. * self.progress) as i32, 5, 2, primary)
        }
        let note = if !self.status.is_empty() {
            self.status.clone()
        } else if mb > 0 {
            format!("Модели для загрузки  ·  {mb} МиБ")
        } else {
            "Перевод без интернета".into()
        };
        txt!(
            &note,
            245,
            if self.busy { 545 } else { 551 },
            380,
            43,
            14,
            500,
            muted
        );
        if let Some((_, r)) = self.targets.iter().find(|v| v.0 == self.focus) {
            DrawFocusRect(c.d, r);
        }
    }
}
unsafe fn theme(h: HWND, dark: bool) {
    windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(
        h,
        20,
        &(dark as i32) as *const i32 as _,
        4,
    );
}
unsafe extern "system" fn window(h: HWND, m: u32, a: usize, b: isize) -> isize {
    let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Panel;
    if p.is_null() {
        return DefWindowProcW(h, m, a, b);
    }
    let s = &mut *p;
    match m {
        WM_CLOSE => {
            if !s.busy {
                PostQuitMessage(0)
            }
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT | WM_PRINTCLIENT => {
            let mut ps = zeroed();
            let dc = if m == WM_PAINT {
                BeginPaint(h, &mut ps)
            } else {
                a as HDC
            };
            let mut rc = zeroed();
            GetClientRect(h, &mut rc);
            let d = CreateCompatibleDC(dc);
            let bm = CreateCompatibleBitmap(dc, rc.right, rc.bottom);
            let old = SelectObject(d, bm);
            s.paint(Canvas { d, k: s.scale });
            BitBlt(dc, 0, 0, rc.right, rc.bottom, d, 0, 0, SRCCOPY);
            SelectObject(d, old);
            DeleteObject(bm);
            DeleteDC(d);
            if m == WM_PAINT {
                EndPaint(h, &ps);
            }
            return 0;
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN => {
            let id = s.hit(b as i16 as i32, (b >> 16) as i16 as i32);
            if s.hover != id {
                s.hover = id;
                InvalidateRect(h, null(), 0);
            }
            if m == WM_LBUTTONDOWN {
                s.focus = 0;
                PostMessageW(h, WM_APP + 7, id as usize, 0);
            }
            if id > 0 {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            }
            return 0;
        }
        WM_KEYDOWN => {
            match a as u16 {
                VK_ESCAPE => {
                    PostMessageW(h, WM_CLOSE, 0, 0);
                }
                VK_TAB => {
                    let n = s.targets.len();
                    if n > 0 {
                        let next = if down(VK_SHIFT) { n - 1 } else { 1 };
                        let i = s
                            .targets
                            .iter()
                            .position(|v| v.0 == s.focus)
                            .map_or(0, |j| (j + next) % n);
                        s.focus = s.targets[i].0;
                        InvalidateRect(h, null(), 0);
                    }
                }
                VK_RETURN | VK_SPACE => {
                    PostMessageW(h, WM_APP + 7, s.focus as usize, 0);
                }
                _ => {}
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, m, a, b)
}
pub unsafe fn show() {
    SetProcessDPIAware();
    let cls = w("SlovoPrefs");
    let _guard = CreateMutexW(null(), 0, w("Local\\SlovoSettingsV2").as_ptr());
    if GetLastError() == ERROR_ALREADY_EXISTS {
        let h = FindWindowW(cls.as_ptr(), null());
        ShowWindow(h, SW_RESTORE);
        SetForegroundWindow(h);
        return;
    }
    let ins = GetModuleHandleW(null());
    let mut wc: WNDCLASSW = zeroed();
    wc.hInstance = ins;
    wc.lpfnWndProc = Some(window);
    wc.lpszClassName = cls.as_ptr();
    wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
    RegisterClassW(&wc);
    let mut work: RECT = zeroed();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut _ as _, 0);
    let scale = (windows_sys::Win32::UI::HiDpi::GetDpiForSystem() as f32 / 96.)
        .min((work.right - work.left - 28) as f32 / W as f32)
        .min((work.bottom - work.top - 72) as f32 / H as f32)
        .max(0.5);
    let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: (W as f32 * scale).round() as i32,
        bottom: (H as f32 * scale).round() as i32,
    };
    AdjustWindowRect(&mut rect, style, 0);
    let bw = rect.right - rect.left;
    let bh = rect.bottom - rect.top;
    let h = CreateWindowExW(
        0,
        cls.as_ptr(),
        w("Слово  ·  Настройки").as_ptr(),
        style,
        (work.left + work.right - bw) / 2,
        (work.top + work.bottom - bh) / 2,
        bw,
        bh,
        null_mut(),
        null_mut(),
        ins,
        null(),
    );
    let cfg = config();
    let lite = cfg.contains("lite");
    let mut state = Box::new(Panel {
        scale,
        dark: fs::read_to_string(dir().join("theme.txt")).is_ok_and(|s| s.trim() == "dark"),
        page: 0,
        hover: 0,
        focus: 0,
        active: [
            !lite,
            lite,
            available(&cfg, 2),
            available(&cfg, 3),
            available(&cfg, 4),
        ],
        local: std::array::from_fn(installed),
        auto: run_key()
            .and_then(|k| k.get_value::<String, _>("Slovo"))
            .is_ok(),
        delay: match cfg.split_whitespace().find_map(|s| s.parse::<u64>().ok()) {
            Some(60) => 0,
            Some(900) => 2,
            _ => 1,
        },
        status: String::new(),
        busy: false,
        progress: 0.,
        targets: Vec::new(),
    });
    SetWindowLongPtrW(h, GWLP_USERDATA, &mut *state as *mut Panel as isize);
    theme(h, state.dark);
    ShowWindow(h, SW_SHOW);
    SetForegroundWindow(h);
    let (tx, rx) = channel::<(bool, String)>();
    SetTimer(h, 1, 160, None);
    let mut msg = zeroed();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if msg.message == WM_TIMER && state.busy {
            if let Ok((ok, detail)) = rx.try_recv() {
                state.busy = false;
                state.local = std::array::from_fn(installed);
                state.status = if ok {
                    "✓  Настройки сохранены"
                } else {
                    "Не удалось сохранить настройки"
                }
                .into();
                if !ok {
                    MessageBoxW(h, w(&detail).as_ptr(), w("Слово").as_ptr(), MB_ICONERROR);
                }
            } else {
                let bytes = fs::metadata(dir().join("slovo-download.part"))
                    .map(|m| m.len())
                    .unwrap_or(0);
                let pending = (0..5).find(|&i| state.active[i] && !installed(i));
                if let Some(i) = pending {
                    state.progress = (bytes as f32 / SIZES[i] as f32).min(1.);
                    state.status = format!("{}  ·  {:.0}%", LANGS[i], state.progress * 100.);
                }
            }
            InvalidateRect(h, null(), 0);
        }
        if msg.message == WM_APP + 7 && !state.busy {
            let id = msg.wParam as usize;
            if id != 0 {
                state.status.clear()
            }
            match id {
                1..=3 => state.page = id as i32 - 1,
                5 => {
                    state.dark = !state.dark;
                    let _ = fs::write(
                        dir().join("theme.txt"),
                        if state.dark { "dark" } else { "light" },
                    );
                    theme(h, state.dark);
                }
                10 | 11 => {
                    state.active[0] = id == 10;
                    state.active[1] = id == 11;
                }
                12..=14 => state.active[id - 10] = !state.active[id - 10],
                55 => state.auto = !state.auto,
                60..=62 => state.delay = id - 60,
                30..=34 => {
                    ShellExecuteW(
                        h,
                        w("open").as_ptr(),
                        w(&url(id - 30)).as_ptr(),
                        null(),
                        null(),
                        SW_SHOW,
                    );
                }
                40..=44 => {
                    let i = id - 40;
                    let current = config();
                    if state.active[i]
                        || if i < 2 {
                            current.contains("lite") == (i == 1)
                        } else {
                            available(&current, i)
                        }
                    {
                        state.status = "Сначала сохраните выбор языков".into();
                    } else if MessageBoxW(
                        h,
                        w(&format!("Удалить пакет «{}» с диска?", LANGS[i])).as_ptr(),
                        w("Слово").as_ptr(),
                        MB_YESNO | MB_ICONQUESTION,
                    ) == IDYES
                    {
                        let path = folder(i);
                        let ok = path.canonicalize().ok().is_some_and(|p| {
                            p.parent() == path.parent().unwrap().canonicalize().ok().as_deref()
                        }) && fs::remove_dir_all(path).is_ok();
                        state.local[i] = installed(i);
                        state.status = if ok {
                            "Пакет удалён"
                        } else {
                            "Файлы заняты. Попробуйте позже."
                        }
                        .into();
                    }
                }
                70 => {
                    let chosen: Vec<_> = (0..5).filter(|&i| state.active[i]).collect();
                    let auto = state.auto;
                    let idle = [60, 300, 900][state.delay];
                    let tx = tx.clone();
                    state.busy = true;
                    state.progress = 0.;
                    state.status = "Проверяю пакеты…".into();

                    std::thread::spawn(move || {
                        let save = || -> ResultT {
                            let mut codes = String::from("en");
                            for i in chosen.iter().copied() {
                                install(i)?;
                                if i > 1 {
                                    codes.push(' ');
                                    codes.push_str(LANG[i])
                                }
                            }
                            let profile = if chosen.contains(&1) {
                                "lite"
                            } else {
                                "standard"
                            };
                            startup(auto)?;
                            let tmp = dir().join("settings.tmp");
                            fs::write(&tmp, format!("{codes} {idle} {profile}"))?;
                            fs::rename(tmp, dir().join("settings.txt"))?;
                            Ok(())
                        };
                        let _ = tx.send(match save() {
                            Ok(()) => (true, "Готово. Настройки применены.".into()),
                            Err(e) => (false, e.to_string()),
                        });
                    });
                }
                _ => {}
            }
            InvalidateRect(h, null(), 0);
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    SetWindowLongPtrW(h, GWLP_USERDATA, 0);
    DestroyWindow(h);
}
