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
#[path = "prefs.rs"]
mod prefs;
pub use prefs::show;
