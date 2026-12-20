use super::*;
use windows::{
    core::HSTRING,
    Win32::{System::Com::*, UI::Shell::*},
};
use windows_sys::Win32::System::{Diagnostics::ToolHelp::*, Threading::*};
use winreg::{enums::*, RegKey};
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn utf(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|v| *v == 0).unwrap_or(buf.len())])
}
pub fn state(folder: &Path, stop: bool) -> i32 {
    process_state(folder, stop, None)
}
// For testing, reject foreign instances and require membership of our job.
pub fn process_state(folder: &Path, stop: bool, job: Option<HANDLE>) -> i32 {
    let target = folder
        .join(r"bin\winws2.exe")
        .to_string_lossy()
        .to_lowercase();
    let mut state = 0;
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return 1;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of_val(&e) as u32;
        let mut more = Process32FirstW(snapshot, &mut e);
        while more != 0 {
            if utf(&e.szExeFile).eq_ignore_ascii_case("winws2.exe") {
                let h = OpenProcess(
                    (if job.is_some() {
                        PROCESS_QUERY_INFORMATION
                    } else {
                        PROCESS_QUERY_LIMITED_INFORMATION
                    }) | if stop { PROCESS_TERMINATE } else { 0 },
                    0,
                    e.th32ProcessID,
                );
                if h.is_null() {
                    state = if job.is_some() { 3 } else { state.max(1) }
                } else {
                    let mut buf = vec![0u16; 32768];
                    let mut len = buf.len() as u32;
                    if QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) == 0 {
                        state = if job.is_some() { 3 } else { state.max(1) }
                    } else if utf(&buf[..len as usize]).to_lowercase() == target {
                        let mut member = 0;
                        if let Some(job) = job {
                            if job.is_null()
                                || windows_sys::Win32::System::JobObjects::IsProcessInJob(
                                    h,
                                    job,
                                    &mut member,
                                ) == 0
                                || member == 0
                            {
                                state = 3
                            } else {
                                state = state.max(2)
                            }
                        } else {
                            state = state.max(2)
                        }
                        if stop && TerminateProcess(h, 0) == 0 {
                            state = 3
                        }
                    } else if job.is_some() {
                        state = 3
                    }
                    CloseHandle(h);
                }
            }
            more = Process32NextW(snapshot, &mut e)
        }
        CloseHandle(snapshot);
    }
    state
}
fn read(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap_or_default()
        .trim_start_matches('\u{feff}')
        .trim()
        .to_owned()
}
pub fn desktop() -> PathBuf {
    unsafe {
        if let Ok(p) = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None) {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0.cast()));
            return s.into();
        }
        PathBuf::from(env::var_os("USERPROFILE").unwrap_or_default()).join("Desktop")
    }
}
pub struct Config {
    pub first_run: bool,
    pub home: PathBuf,
    pub folder: PathBuf,
    pub vpn: PathBuf,
    pub profiles: Vec<String>,
    pub selected: String,
    pub version: String,
}
fn order(s: &str) -> String {
    let mut out = String::new();
    let mut bytes = s.chars().peekable();
    while let Some(c) = bytes.next() {
        if c.is_ascii_digit() {
            let mut n = c.to_string();
            while bytes.peek().is_some_and(|x| x.is_ascii_digit()) {
                n.push(bytes.next().unwrap());
            }
            out += &format!("{n:0>6}");
        } else {
            out.push(c)
        }
    }
    out
}
fn list(folder: &Path, ext: &str) -> Vec<PathBuf> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|s| s.eq_ignore_ascii_case(ext)) && p.is_file())
        .collect()
}
fn profiles(folder: &Path) -> Vec<String> {
    if !folder.join(r"bin\winws2.exe").is_file() {
        return vec![];
    }
    let mut v: Vec<_> = list(folder, "bat")
        .into_iter()
        .filter_map(|p| Some(p.file_stem()?.to_str()?.to_owned()))
        .filter(|s| s.to_lowercase().starts_with("general"))
        .collect();
    v.sort_by_cached_key(|s| order(s));
    v
}
impl Config {
    pub fn load(home: PathBuf) -> Self {
        let data = read(&home.join("paths.txt"));
        let mut lines = data.lines();
        let mut first_run = true;
        let mut folder = desktop().join("zapret-discord-youtube-2.0.0");
        let mut vpn = PathBuf::from(r"E:\INCY\incy.exe");
        if let (Some(a), Some(b)) = (lines.next(), lines.next()) {
            if Path::new(a).is_absolute()
                && Path::new(b).is_absolute()
                && b.to_lowercase().ends_with(".exe")
            {
                first_run = false;
                folder = a.into();
                vpn = b.into()
            }
        }
        let mut cfg = Self {
            first_run,
            home,
            folder,
            vpn,
            profiles: vec![],
            selected: String::new(),
            version: String::new(),
        };
        cfg.refresh();
        cfg
    }
    pub fn refresh(&mut self) {
        self.profiles = profiles(&self.folder);
        let prior = read(&self.home.join("profile.txt"));
        self.selected = self
            .profiles
            .iter()
            .find(|p| **p == prior)
            .or_else(|| self.profiles.iter().find(|p| *p == "general (ALT11)"))
            .or(self.profiles.first())
            .cloned()
            .unwrap_or_default();
        let file = fs::read(self.folder.join("service.bat")).unwrap_or_default();
        self.version = String::from_utf8_lossy(&file)
            .lines()
            .take(15)
            .find_map(|s| {
                Some(
                    s.split_once("LOCAL_VERSION=")?
                        .1
                        .chars()
                        .take_while(|c| c.is_ascii_digit() || *c == '.')
                        .collect(),
                )
            })
            .unwrap_or_default();
    }
    pub fn save_profile(&mut self, p: &str) -> Result<(), String> {
        if !self.profiles.iter().any(|v| v == p) {
            return Err("Профиль не найден".into());
        }
        let tmp = self.home.join("profile.tmp");
        fs::write(&tmp, p).map_err(err)?;
        fs::rename(tmp, self.home.join("profile.txt")).map_err(err)?;
        self.selected = p.into();
        Ok(())
    }
    pub fn pick(&mut self, hwnd: HWND, zap: bool) -> Result<(), String> {
        let title = if zap {
            "Выберите папку Zapret с файлами general*.bat"
        } else {
            "Выберите папку с программой VPN"
        };
        let current = if zap {
            &self.folder
        } else {
            self.vpn.parent().unwrap_or(Path::new(""))
        };
        let Some(dir) = dialog(hwnd, current, title, true).map_err(err)? else {
            return Ok(());
        };
        let mut vpn = self.vpn.clone();
        let mut folder = self.folder.clone();
        if zap {
            if profiles(&dir).is_empty() {
                return Err("В папке нужны профили general*.bat и bin\\winws2.exe. Прежняя папка сохранена.".into());
            }
            if state(&folder, false) != 0 {
                return Err("Сначала выключите Zapret.".into());
            }
            folder = dir;
        } else {
            let files: Vec<_> = list(&dir, "exe")
                .into_iter()
                .filter(|p| {
                    let s = p.file_name().unwrap().to_string_lossy().to_lowercase();
                    !["unins", "setup", "installer", "update", "crashpad"]
                        .iter()
                        .any(|x| s.starts_with(x))
                })
                .collect();
            vpn = if dir.join("incy.exe").is_file() {
                dir.join("incy.exe")
            } else {
                match files.len() {
                    0 => {
                        return Err(
                            "В папке не найдено приложение VPN. Прежняя папка сохранена.".into(),
                        )
                    }
                    1 => files[0].clone(),
                    _ => {
                        let Some(file) =
                            dialog(hwnd, &dir, "Выберите программу VPN", false).map_err(err)?
                        else {
                            return Ok(());
                        };
                        if !files.contains(&file) {
                            return Err("Выберите приложение из указанной папки VPN.".into());
                        }
                        file
                    }
                }
            };
        }
        if !self.first_run {
            self.write_paths(&folder, &vpn)?;
        }
        self.folder = folder;
        self.vpn = vpn;
        self.refresh();
        Ok(())
    }
    pub fn finish_setup(&mut self) -> Result<(), String> {
        self.refresh();
        if self.profiles.is_empty() {
            return Err(
                "Выберите папку Zapret с профилями general*.bat и файлом bin\\winws2.exe.".into(),
            );
        }
        if !self.vpn.is_file()
            || !self
                .vpn
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        {
            return Err("Выберите папку с программой VPN.".into());
        }
        self.write_paths(&self.folder, &self.vpn)?;
        self.first_run = false;
        Ok(())
    }
    fn write_paths(&self, folder: &Path, vpn: &Path) -> Result<(), String> {
        let tmp = self.home.join("paths-rust.tmp");
        fs::write(
            &tmp,
            format!("{}\r\n{}\r\n", folder.display(), vpn.display()),
        )
        .map_err(err)?;
        fs::rename(tmp, self.home.join("paths.txt")).map_err(err)?;
        Ok(())
    }
}
fn dialog(
    hwnd: HWND,
    current: &Path,
    title: &str,
    folder: bool,
) -> windows::core::Result<Option<PathBuf>> {
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let mut flags =
            dlg.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR | FOS_PATHMUSTEXIST;
        flags |= if folder {
            FOS_PICKFOLDERS
        } else {
            FOS_FILEMUSTEXIST
        };
        dlg.SetOptions(flags)?;
        dlg.SetTitle(&HSTRING::from(title))?;
        if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(
            &HSTRING::from(current.as_os_str()),
            None,
        ) {
            let _ = dlg.SetFolder(&item);
        }
        if let Err(e) = dlg.Show(Some(windows::Win32::Foundation::HWND(hwnd))) {
            if e.code().0 as u32 == 0x800704c7 {
                return Ok(None);
            }
            return Err(e);
        }
        let p = dlg.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let s = p.to_string();
        CoTaskMemFree(Some(p.0.cast()));
        Ok(Some(s?.into()))
    }
}
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const KEY: &str = "ZapretPanel";
fn auto_cmd() -> String {
    format!("\"{}\"", env::current_exe().unwrap().display())
}
pub fn startup() -> (bool, bool) {
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let enabled = root
        .open_subkey(RUN)
        .and_then(|k| k.get_value::<String, _>(KEY))
        .is_ok_and(|s| s.eq_ignore_ascii_case(&auto_cmd()));
    let blocked = enabled
        && root
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run")
            .and_then(|k| k.get_raw_value(KEY))
            .is_ok_and(|v| matches!(v.bytes.first(), Some(3 | 7)));
    (enabled, blocked)
}
pub fn set_startup(enable: bool) -> Result<(), String> {
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(RUN)
        .map_err(err)?;
    if enable {
        k.set_value(KEY, &auto_cmd()).map_err(err)?
    } else if startup().0 {
        k.delete_value(KEY).map_err(err)?
    }
    Ok(())
}
pub fn launch(hwnd: HWND, file: &Path, params: &str, admin: bool) -> Result<(), String> {
    let dir = wide(&file.parent().unwrap_or(Path::new("")).to_string_lossy());
    let r = unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            hwnd,
            wide(if admin { "runas" } else { "open" }).as_ptr(),
            wide(&file.to_string_lossy()).as_ptr(),
            wide(params).as_ptr(),
            if dir.len() > 1 {
                dir.as_ptr()
            } else {
                std::ptr::null()
            },
            if admin { 7 } else { 1 },
        )
    };
    if r as isize <= 32 {
        Err(format!(
            "Не удалось открыть {}. Проверьте путь и права доступа.",
            file.display()
        ))
    } else {
        Ok(())
    }
}
#[test]
fn profile_order() {
    assert!(order("general (ALT2)") < order("general (ALT11)"))
}

#[test]
fn config_roundtrip() {
    let home = env::temp_dir().join(format!("ZapretGlass-rust-test-{}", std::process::id()));
    let dir = home.join("папка с пробелами");
    fs::create_dir_all(dir.join("bin")).unwrap();
    for name in [
        r"bin\winws2.exe",
        "general (ALT11).bat",
        "general (ALT2).bat",
        "ignore.bat",
        "service.bat",
    ] {
        fs::write(dir.join(name), "set \"LOCAL_VERSION=2.0.0\"").unwrap()
    }
    let mut initial = Config::load(home.clone());
    assert!(initial.first_run);
    initial.folder = dir.clone();
    initial.vpn = dir.join("Пример VPN.exe");
    assert!(initial.finish_setup().is_err());
    assert!(!home.join("paths.txt").exists());
    fs::write(&initial.vpn, "").unwrap();
    initial.finish_setup().unwrap();
    let saved = Config::load(home.clone());
    assert!(!saved.first_run);
    assert_eq!(saved.folder, dir);
    assert_eq!(saved.vpn, initial.vpn);
    fs::remove_file(&initial.vpn).unwrap();
    let mut cfg = Config::load(home.clone());
    assert_eq!(cfg.version, "2.0.0");
    assert_eq!(cfg.profiles, ["general (ALT2)", "general (ALT11)"]);
    assert_eq!(cfg.selected, "general (ALT11)");
    assert!(cfg.save_profile("ignore").is_err());
    cfg.save_profile("general (ALT2)").unwrap();
    assert_eq!(Config::load(home.clone()).selected, "general (ALT2)");
    for name in [
        r"bin\winws2.exe",
        "general (ALT11).bat",
        "general (ALT2).bat",
        "ignore.bat",
        "service.bat",
    ] {
        fs::remove_file(dir.join(name)).unwrap()
    }
    for name in ["paths.txt", "profile.txt"] {
        fs::remove_file(home.join(name)).unwrap()
    }
    for path in [dir.join("bin"), dir, home] {
        fs::remove_dir(path).unwrap()
    }
}
