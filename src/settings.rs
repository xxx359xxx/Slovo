use super::*;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
use winreg::{enums::*, RegKey};
pub fn dir() -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_owned()
}
const NAMES: [&str; 5] = [
    "translate-en_ru-1_9",
    "translate-en_ru-1_7",
    "translate-de_en-1_3",
    "translate-fr_en-1_9",
    "translate-es_en-1_9",
];
const HASH: [&str; 5] = [
    "591D743AE103752B88FFC38785C50421320F4EFF93C8967E0D3D2E14D4E27811",
    "924CD2EF3D8A757D8E4B651F437588A45EFFC8722887556D3985A5B0488B7736",
    "BECC2B0011F8249FCB89BE9ECB75BA0D876B1FAB93C28EE6FF0420936897D637",
    "3B3052FEE6BB1E8E8E632A26A723EB2A2C7710DFE73BA61FFD9B83E85D4F14C1",
    "C54DF2B62FCEAF54A3CE5D97DB6BF56EFD7940063329F6778F4212D2ACB370D4",
];
fn url(i: usize) -> String {
    format!("https://argos-net.com/v1/{}.argosmodel", NAMES[i])
}
fn folder(i: usize) -> PathBuf {
    dir().join("SlovoLocal").join(NAMES[i])
}
fn installed(i: usize) -> bool {
    folder(i).join("model/model.bin").exists()
}
pub fn config() -> String {
    fs::read_to_string(dir().join("settings.txt")).unwrap_or_else(|_| "en 300 standard".into())
}
pub fn available(c: &str, i: usize) -> bool {
    i == 0 || c.split_whitespace().any(|v| v == LANG[i])
}
type ResultT = Result<(), Box<dyn std::error::Error>>;
fn fetch(url: &str, hash: &str, to: &Path) -> ResultT {
    let file = dir().join("slovo-download.part");
    let curl = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/curl.exe");
    let ok = Command::new(curl)
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--retry",
            "2",
            "--connect-timeout",
            "20",
            "--max-time",
            "600",
            url,
            "-o",
        ])
        .arg(&file)
        .creation_flags(0x08000000)
        .status()?;
    if !ok.success() {
        return Err("Не удалось скачать файл. Проверьте интернет.".into());
    }
    let mut sha = Sha256::new();
    std::io::copy(&mut fs::File::open(&file)?, &mut sha)?;
    if !format!("{:x}", sha.finalize()).eq_ignore_ascii_case(hash) {
        return Err("Контрольная сумма не совпала.".into());
    }
    let mut zip = zip::ZipArchive::new(fs::File::open(&file)?)?;
    for i in 0..zip.len() {
        let mut item = zip.by_index(i)?;
        if item.is_dir() || item.name().contains("/stanza/") {
            continue;
        }
        let target = to.join(item.enclosed_name().ok_or("Недопустимый путь")?);
        fs::create_dir_all(target.parent().unwrap())?;
        std::io::copy(&mut item, &mut fs::File::create(target)?)?;
    }
    drop(zip);
    fs::remove_file(file)?;
    Ok(())
}
pub fn setup() -> ResultT {
    let rt = dir().join("runtime");
    if !rt.join("base-ready").exists() || !rt.join("python.exe").exists() {
        fetch(
            "https://www.python.org/ftp/python/3.14.11/python-3.14.11-embed-amd64.zip",
            "52B9775FE08EB7344068FB2EA161482CD78FDCCBBE921603271CD60AAAEC5964",
            &rt,
        )?
    }
    fs::write(rt.join("base-ready"), "")?;
    for line in include_str!("../packages.tsv").lines() {
        let (u, h) = line.split_once('\t').unwrap();
        let flag = rt.join(h);
        if !flag.exists() {
            fetch(u, h, &rt.join("packages"))?;
            fs::write(flag, "")?
        }
    }
    fs::write(rt.join("ready"), "")?;
    Ok(())
}
fn install(i: usize) -> ResultT {
    if installed(i) {
        return Ok(());
    }
    let staging = dir().join("incoming");
    fetch(&url(i), HASH[i], &staging)?;
    fs::create_dir_all(dir().join("SlovoLocal"))?;
    fs::rename(staging.join(NAMES[i]), folder(i))?;
    Ok(())
}
fn run_key() -> std::io::Result<RegKey> {
    Ok(RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")?
        .0)
}
fn startup(on: bool) -> ResultT {
    let key = run_key()?;
    if on {
        key.set_value(
            "Slovo",
            &format!("\"{}\"", std::env::current_exe()?.display()),
        )?
    } else if key.get_value::<String, _>("Slovo").is_ok() {
        key.delete_value("Slovo")?
    }
    Ok(())
}
pub fn open() {
    let _ = Command::new(std::env::current_exe().unwrap())
        .arg("--settings")
        .spawn();
}
unsafe extern "system" fn window(h: HWND, m: u32, a: usize, b: isize) -> isize {
    if m == WM_COMMAND {
        PostMessageW(h, WM_APP + 7, a & 65535, 0);
        return 0;
    }
    if m == WM_CLOSE {
        PostMessageW(h, WM_APP + 7, 99, 0);
        return 0;
    }
    if m == WM_CTLCOLORSTATIC {
        SetBkColor(a as _, 0xffffff);
        SetTextColor(
            a as _,
            if GetDlgCtrlID(b as HWND) == 90 {
                0xc94455
            } else {
                0x392417
            },
        );
        return GetStockObject(WHITE_BRUSH) as isize;
    }
    DefWindowProcW(h, m, a, b)
}
pub unsafe fn show() {
    SetProcessDPIAware();
    let cls = w("SlovoPrefs");
    let _guard = CreateMutexW(null(), 0, w("Local\\SlovoSettingsV2").as_ptr());
    if GetLastError() == ERROR_ALREADY_EXISTS {
        SetForegroundWindow(FindWindowW(cls.as_ptr(), null()));
        return;
    }
    let ins = GetModuleHandleW(null());
    let mut wc: WNDCLASSW = zeroed();
    wc.hInstance = ins;
    wc.lpfnWndProc = Some(window);
    wc.hbrBackground = GetStockObject(WHITE_BRUSH) as _;
    wc.lpszClassName = cls.as_ptr();
    wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
    RegisterClassW(&wc);
    let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForSystem() as i32;
    let px = |x: i32| x * dpi / 96;
    let h = CreateWindowExW(
        0,
        cls.as_ptr(),
        w("Слово  ·  Настройки").as_ptr(),
        WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        px(642),
        px(591),
        null_mut(),
        null_mut(),
        ins,
        null(),
    );
    let add = |id: i32, s: &str, x, y, width, height, style: i32, size: i32, bold| {
        let class = if style < 0 { "STATIC" } else { "BUTTON" };
        let c = CreateWindowExW(
            0,
            w(class).as_ptr(),
            w(s).as_ptr(),
            WS_VISIBLE
                | WS_CHILD
                | if style < 0 {
                    0
                } else {
                    style as u32 | WS_TABSTOP
                },
            px(x),
            px(y),
            px(width),
            px(height),
            h,
            id as _,
            ins,
            null(),
        );
        let font = CreateFontW(
            -px(size),
            0,
            0,
            0,
            if bold { 650 } else { 400 },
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
    let cfg = config();
    let check = |id, v: bool| {
        SendMessageW(GetDlgItem(h, id), 0xf1, v as usize, 0);
    };
    let checked = |id| SendMessageW(GetDlgItem(h, id), 0xf0, 0, 0) == 1;
    add(90, "Слово", 24, 15, 98, 36, -1, 26, true);
    add(91, "Языки и модели", 125, 21, 365, 28, -1, 19, true);
    add(
        92,
        "Выберите один пакет EN → RU. Остальные языки переводятся через него.",
        24,
        60,
        585,
        28,
        -1,
        14,
        false,
    );
    let captions = [
        "Английский  ·  1.9   /   187 МиБ",
        "Английский  ·  1.7   /   119 МиБ",
        "Немецкий   → EN   /   144 МиБ",
        "Французский → EN   /   64 МиБ",
        "Испанский  → EN   /   272 МиБ",
    ];
    for i in 0..5 {
        let y = 96 + i * 42;
        add(
            10 + i,
            captions[i as usize],
            24,
            y,
            272,
            30,
            if i < 2 {
                BS_RADIOBUTTON
            } else {
                BS_AUTOCHECKBOX
            },
            15,
            false,
        );
        check(
            10 + i,
            if i < 2 {
                cfg.contains("lite") == (i == 1)
            } else {
                available(&cfg, i as usize)
            },
        );
        add(
            20 + i,
            if installed(i as usize) {
                "Установлен"
            } else {
                "Нет на диске"
            },
            301,
            y + 5,
            110,
            24,
            -1,
            14,
            false,
        );
        add(30 + i, "Ссылка", 414, y, 82, 29, 0, 14, false);
        add(40 + i, "Удалить", 505, y, 92, 29, 0, 14, false);
    }
    add(
        55,
        "Запускать при входе в Windows",
        24,
        317,
        320,
        28,
        BS_AUTOCHECKBOX,
        15,
        false,
    );
    check(
        55,
        run_key()
            .and_then(|k| k.get_value::<String, _>("Slovo"))
            .is_ok(),
    );
    add(
        56,
        "Выгружать движок через",
        24,
        358,
        224,
        26,
        -1,
        15,
        false,
    );
    let mut idle = cfg
        .split_whitespace()
        .find_map(|s| s.parse::<usize>().ok())
        .unwrap_or(300);
    for (j, v) in [60, 300, 900].iter().enumerate() {
        add(
            60 + j as i32,
            &format!("{} мин", v / 60),
            244 + j as i32 * 103,
            352,
            100,
            32,
            BS_RADIOBUTTON,
            15,
            false,
        );
        check(60 + j as i32, idle == *v)
    }
    let status = add(
        80,
        "Размеры указаны для загрузки. Неотмеченные пакеты останутся на диске.",
        24,
        405,
        576,
        57,
        -1,
        14,
        false,
    );
    add(
        70,
        "Скачать и сохранить",
        24,
        479,
        225,
        39,
        BS_DEFPUSHBUTTON,
        16,
        true,
    );
    add(99, "Закрыть", 486, 479, 110, 39, 0, 15, false);
    ShowWindow(h, SW_SHOW);
    SetForegroundWindow(h);
    let (tx, rx) = channel::<(bool, String)>();
    let mut busy = false;
    SetTimer(h, 1, 160, None);
    let mut msg = zeroed();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if msg.message == WM_TIMER {
            if busy {
                if let Ok(m) = fs::metadata(dir().join("slovo-download.part")) {
                    SetWindowTextW(status,w(&format!("Загрузка текущего файла  ·  {:.1} МиБ. После скачивания проверим SHA-256.",m.len() as f64/1048576.)).as_ptr());
                }
            }
            if let Ok((ok, s)) = rx.try_recv() {
                busy = false;
                EnableWindow(GetDlgItem(h, 99), 1);
                SetWindowTextW(status, w(&s).as_ptr());
                for id in 10..=70 {
                    let c = GetDlgItem(h, id);
                    if !c.is_null() {
                        EnableWindow(c, 1);
                    }
                }
                for i in 0..5 {
                    SetWindowTextW(
                        GetDlgItem(h, 20 + i),
                        w(if installed(i as usize) {
                            "Установлен"
                        } else {
                            "Нет на диске"
                        })
                        .as_ptr(),
                    );
                }
                if ok {
                    SetWindowTextW(GetDlgItem(h, 70), w("Сохранить").as_ptr());
                }
            }
        }
        if msg.message == WM_APP + 7 && !busy {
            let id = msg.wParam as i32;
            match id {
                99 => break,
                10 | 11 => {
                    check(10, id == 10);
                    check(11, id == 11);
                }
                60..=62 => {
                    idle = [60, 300, 900][(id - 60) as usize];
                    for j in 60..=62 {
                        check(j, j == id)
                    }
                }
                30..=34 => {
                    ShellExecuteW(
                        h,
                        w("open").as_ptr(),
                        w(&url((id - 30) as usize)).as_ptr(),
                        null(),
                        null(),
                        SW_SHOW,
                    );
                }
                40..=44 => {
                    let i = (id - 40) as usize;
                    let current = config();
                    if !installed(i) {
                        continue;
                    }
                    if checked(10 + i as i32)
                        || if i < 2 {
                            current.contains("lite") == (i == 1)
                        } else {
                            available(&current, i)
                        }
                    {
                        SetWindowTextW(status,w("Сначала отключите этот пакет и сохраните настройки. Для английского выберите другую версию.").as_ptr());
                        continue;
                    }
                    if MessageBoxW(
                        h,
                        w(captions[i]).as_ptr(),
                        w("Удалить пакет с диска?").as_ptr(),
                        MB_YESNO | MB_ICONQUESTION,
                    ) == IDYES
                    {
                        let path = folder(i);
                        let ok = path.canonicalize().ok().is_some_and(|p| {
                            p.parent() == path.parent().unwrap().canonicalize().ok().as_deref()
                        }) && fs::remove_dir_all(path).is_ok();
                        if ok {
                            SetWindowTextW(
                                GetDlgItem(h, 20 + i as i32),
                                w("Нет на диске").as_ptr(),
                            );
                        }
                        SetWindowTextW(
                            status,
                            w(if ok {
                                "Пакет удалён."
                            } else {
                                "Файлы заняты. Попробуйте позже."
                            })
                            .as_ptr(),
                        );
                    }
                }
                70 => {
                    let chosen: Vec<_> = (0..5).filter(|i| checked(10 + *i as i32)).collect();
                    let auto = checked(55);
                    EnableWindow(GetDlgItem(h, 99), 0);
                    let tx = tx.clone();
                    busy = true;
                    for id in 10..=70 {
                        let c = GetDlgItem(h, id);
                        if !c.is_null() {
                            EnableWindow(c, 0);
                        }
                    }
                    SetWindowTextW(
                        status,
                        w("Подготовка и проверка пакетов… Загрузка может занять несколько минут.")
                            .as_ptr(),
                    );
                    std::thread::spawn(move || {
                        let save = || -> ResultT {
                            if !dir().join("runtime/ready").exists()
                                || !dir().join("runtime/python.exe").exists()
                            {
                                setup()?
                            }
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
        }
        if IsDialogMessageW(h, &msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    DestroyWindow(h);
}
