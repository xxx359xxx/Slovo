use base64::{engine::general_purpose::STANDARD as B, Engine};
use sentencepiece_rs::SentencePieceProcessor;
use std::os::windows::ffi::OsStrExt;
use std::{
    collections::HashMap,
    ffi::{c_char, c_void, CString},
    fs,
    io::{self, BufRead, Write},
    path::Path,
};
use windows_sys::Win32::System::LibraryLoader::*;
type Handle = *mut c_void;
type Open = unsafe extern "C" fn(*const c_char, i32) -> Handle;
type Close = unsafe extern "C" fn(Handle);
type Emit = unsafe extern "C" fn(Handle, *const u8, usize);
type Run = unsafe extern "C" fn(Handle, *const *const c_char, usize, i32, Emit, Handle) -> i32;
struct Api {
    _dll: Handle,
    open: Open,
    close: Close,
    run: Run,
}
impl Api {
    unsafe fn load(path: &Path) -> Result<Self, io::Error> {
        // Search the bridge directory and System32 only.
        let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        let dll = LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), 0x900);
        if dll.is_null() {
            return Err(io::Error::last_os_error());
        }
        let sym = |s: &[u8]| GetProcAddress(dll, s.as_ptr()).ok_or_else(io::Error::last_os_error);
        Ok(Self {
            open: std::mem::transmute(sym(b"sl_open\0")?),
            close: std::mem::transmute(sym(b"sl_drop\0")?),
            run: std::mem::transmute(sym(b"sl_run\0")?),
            _dll: dll,
        })
    }
}
unsafe extern "C" fn emit(s: Handle, p: *const u8, len: usize) {
    let out = &mut *(s as *mut Vec<String>);
    out.push(String::from_utf8_lossy(std::slice::from_raw_parts(p, len)).into_owned());
}
type Pairs = HashMap<(String, String), usize>;
enum Tokens {
    Sp(Box<SentencePieceProcessor>),
    Bpe(Pairs),
}
fn bpe(ranks: &Pairs, text: &str) -> Vec<String> {
    let mut spaced = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() || c == '_' || c.is_whitespace() {
            spaced.push(c)
        } else {
            spaced.extend([' ', c, ' '])
        }
    }
    let mut out = vec![];
    for word in spaced.split_whitespace() {
        let mut parts = word.chars().map(|c| c.to_string()).collect::<Vec<_>>();
        if parts.len() > 1 {
            parts.last_mut().unwrap().push_str("</w>");
            while let Some((_, a, b)) = parts
                .windows(2)
                .filter_map(|x| {
                    ranks
                        .get(&(x[0].clone(), x[1].clone()))
                        .map(|r| (*r, x[0].clone(), x[1].clone()))
                })
                .min_by_key(|p| p.0)
            {
                let mut next = Vec::new();
                let mut it = parts.into_iter().peekable();
                while let Some(v) = it.next() {
                    if v == a && it.peek() == Some(&b) {
                        next.push(v + &it.next().unwrap())
                    } else {
                        next.push(v)
                    }
                }
                parts = next;
            }
            if let Some(t) = parts.last_mut() {
                *t = t.trim_end_matches("</w>").into()
            }
        }
        for i in 0..parts.len().saturating_sub(1) {
            parts[i].push_str("@@")
        }
        out.extend(parts);
    }
    out
}
struct Model<'a> {
    api: &'a Api,
    handle: Handle,
    tok: Tokens,
}
impl Drop for Model<'_> {
    fn drop(&mut self) {
        unsafe { (self.api.close)(self.handle) }
    }
}
impl<'a> Model<'a> {
    fn new(api: &'a Api, code: &str, lite: bool) -> Option<Self> {
        let name = match code {
            "de" => "de_en-1_3",
            "fr" => "fr_en-1_9",
            "es" => "es_en-1_9",
            "en" if lite => "en_ru-1_7",
            "en" => "en_ru-1_9",
            _ => return None,
        };
        let folder = format!("SlovoLocal/translate-{name}");
        let tok = if code == "es" {
            Tokens::Bpe(
                fs::read_to_string(format!("{folder}/bpe.model"))
                    .ok()?
                    .lines()
                    .skip(1)
                    .enumerate()
                    .filter_map(|(i, line)| {
                        let (a, b) = line.split_once(' ')?;
                        Some(((a.to_owned(), b.to_owned()), i))
                    })
                    .collect(),
            )
        } else {
            Tokens::Sp(Box::new(
                SentencePieceProcessor::open(format!("{folder}/sentencepiece.model"))
                    .map_err(|e| eprintln!("{e}"))
                    .ok()?,
            ))
        };
        let path = CString::new(format!("{folder}/model")).ok()?;
        let handle = unsafe { (api.open)(path.as_ptr(), (code == "es") as i32) };
        if handle.is_null() {
            return None;
        }
        Some(Self { api, handle, tok })
    }
    fn translate(&self, text: &str) -> Option<String> {
        let mut out = Vec::new();
        let es = matches!(self.tok, Tokens::Bpe(_));
        let mut start = 0;
        for (at, _) in text
            .char_indices()
            .filter(|&(i, c)| {
                c == '\n' || c.is_whitespace() && text[..i].ends_with(['.', '!', '?'])
            })
            .chain([(text.len(), ' ')])
        {
            let line = text[start..at].trim();
            start = at;
            if line.is_empty() {
                continue;
            }
            let tokens = match &self.tok {
                Tokens::Sp(sp) => sp.encode(line).ok()?,
                Tokens::Bpe(ranks) => bpe(ranks, line),
            };
            let mut rest = &tokens[..];
            while !rest.is_empty() {
                let mut n = rest.len().min(180);
                if n < rest.len() {
                    n = (111..=180)
                        .rev()
                        .find(|&i| rest[i].starts_with('▁') || es && !rest[i - 1].ends_with("@@"))
                        .unwrap_or(n)
                }
                let src: Vec<_> = rest[..n]
                    .iter()
                    .map(|s| CString::new(s.as_str()))
                    .collect::<Result<_, _>>()
                    .ok()?;
                let ptrs: Vec<_> = src.iter().map(|s| s.as_ptr()).collect();
                let mut result = Vec::<String>::new();
                if unsafe {
                    (self.api.run)(
                        self.handle,
                        ptrs.as_ptr(),
                        n,
                        es as i32,
                        emit,
                        &mut result as *mut _ as Handle,
                    )
                } == 0
                {
                    return None;
                }
                out.push(match &self.tok {
                    Tokens::Sp(sp) => sp.decode(&result).ok()?.replace('▁', " ").trim().to_owned(),
                    Tokens::Bpe(_) => result
                        .join(" ")
                        .replace("@@ ", "")
                        .replace(" .", ".")
                        .replace("&apos;", "'")
                        .replace("&quot;", "\"")
                        .replace("&amp;", "&"),
                });
                rest = &rest[n..];
            }
        }
        Some(out.join(" "))
    }
}
fn detect(text: &str) -> &'static str {
    let lower = text.to_lowercase();
    let q = lower.trim_matches(|c: char| !c.is_alphabetic());
    match q {
        "hola" | "gracias" | "buenos días" => "es",
        "bonjour" | "merci" | "salut" => "fr",
        "hallo" | "danke" | "guten tag" | "guten morgen" | "guten abend" => "de",
        _ if q.is_ascii() && (q.len() < 8 || !q.contains(' ')) => "en",
        _ => match whatlang::Detector::with_allowlist(vec![
            whatlang::Lang::Eng,
            whatlang::Lang::Deu,
            whatlang::Lang::Fra,
            whatlang::Lang::Spa,
        ])
        .detect_lang(text)
        {
            Some(whatlang::Lang::Deu) => "de",
            Some(whatlang::Lang::Fra) => "fr",
            Some(whatlang::Lang::Spa) => "es",
            _ => "en",
        },
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?;
    let root = exe.parent().unwrap();
    std::env::set_current_dir(root)?;
    let api = unsafe { Api::load(&root.join("native").join("slovo_bridge.dll"))? };
    let cfg = fs::read_to_string("settings.txt")?;
    let lite = cfg.contains("lite");
    let mut ru = None;
    let mut other: Option<(String, Model)> = None;
    for line in io::stdin().lock().lines() {
        let line = line?;
        let mut request = || -> Option<String> {
            let (lang, data) = line.split_once(':')?;
            let text = String::from_utf8(B.decode(data).ok()?).ok()?;
            let code = if lang == "auto" { detect(&text) } else { lang };
            if !cfg.split_whitespace().any(|c| c == code) {
                return Some("skip:".into());
            }
            let english = if code == "en" {
                other = None;
                text
            } else {
                if other.as_ref().map(|p| p.0.as_str()) != Some(code) {
                    drop(other.take());
                    other = Some((code.into(), Model::new(&api, code, lite)?))
                }
                other.as_ref()?.1.translate(&text)?
            };
            if ru.is_none() {
                ru = Some(Model::new(&api, "en", lite)?)
            }
            Some(format!(
                "{}:{}",
                code,
                B.encode(ru.as_ref()?.translate(&english)?)
            ))
        };
        println!("{}", request().unwrap_or_else(|| "error:".into()));
        io::stdout().flush()?;
    }
    Ok(())
}

#[test]
fn languages() {
    for (q, expected) in [
        ("Guten Morgen", "de"),
        ("Bonjour, comment allez-vous ?", "fr"),
        ("Hola, ¿cómo estás?", "es"),
        ("Nunca es demasiado tarde para aprender algo nuevo.", "es"),
        ("Life is full of wonderful surprises.", "en"),
        ("The best way to predict the future is to create it.", "en"),
        ("Hello world", "en"),
        ("Guten Morgen, wie geht es dir?", "de"),
    ] {
        assert_eq!(detect(q), expected, "{q}");
    }
}
