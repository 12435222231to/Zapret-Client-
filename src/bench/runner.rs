//! Elevated side only runs profiles discovered in its own saved configuration.
//! An auto-reset event pair per response and an acknowledgement keep the clients
//! in lockstep. Each batch tree is isolated, even if its cmd exits immediately.
use super::*;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows_sys::Win32::System::JobObjects::*;

use windows_sys::Win32::UI::Shell::*;
use winreg::{enums::*, RegKey};

fn handle(h: HANDLE) -> Result<OwnedHandle, String> {
    if h.is_null() {
        Err(std::io::Error::last_os_error().to_string())
    } else {
        Ok(unsafe { OwnedHandle::from_raw_handle(h) })
    }
}
fn event(id: &str, key: &str, create: bool) -> Result<OwnedHandle, String> {
    let name = wide(&format!(r"Local\ZapretGlass.Bench.{id}.{key}"));
    unsafe {
        if create {
            SetLastError(0);
            let e = handle(CreateEventW(
                null(),
                (key == "stop") as i32,
                0,
                name.as_ptr(),
            ))?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                return Err("Тест уже запущен".into());
            }
            Ok(e)
        } else {
            handle(OpenEventW(
                EVENT_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE,
                0,
                name.as_ptr(),
            ))
        }
    }
}
struct Signals {
    ok: OwnedHandle,
    fail: OwnedHandle,
    next: OwnedHandle,
    stop: OwnedHandle,
}
impl Signals {
    fn new(id: &str, create: bool) -> Result<Self, String> {
        Ok(Self {
            ok: event(id, "ok", create)?,
            fail: event(id, "fail", create)?,
            next: event(id, "next", create)?,
            stop: event(id, "stop", create)?,
        })
    }
    fn stopped(&self, parent: &OwnedHandle, ms: u32) -> bool {
        unsafe {
            WaitForMultipleObjects(
                2,
                [self.stop.as_raw_handle(), parent.as_raw_handle()].as_ptr(),
                0,
                ms,
            ) != WAIT_TIMEOUT
        }
    }
    fn reply(&self, parent: &OwnedHandle, ok: bool) -> bool {
        unsafe {
            SetEvent(if ok {
                self.ok.as_raw_handle()
            } else {
                self.fail.as_raw_handle()
            });
            WaitForMultipleObjects(
                3,
                [
                    self.stop.as_raw_handle(),
                    parent.as_raw_handle(),
                    self.next.as_raw_handle(),
                ]
                .as_ptr(),
                0,
                180_000,
            ) == WAIT_OBJECT_0 + 2
        }
    }
}

pub struct Runner {
    events: Signals,
    process: OwnedHandle,
}
impl Drop for Runner {
    fn drop(&mut self) {
        unsafe {
            SetEvent(self.events.stop.as_raw_handle());
            WaitForSingleObject(self.process.as_raw_handle(), 4000);
        }
    }
}
impl Runner {
    pub fn start(stamp: u64) -> Result<Self, String> {
        let id = format!("{}-{stamp}", std::process::id());
        let events = Signals::new(&id, true)?;
        let exe = wide(&env::current_exe().map_err(err)?.to_string_lossy());
        let params = wide(&format!("--profile-test {id}"));
        let verb = wide("runas");
        unsafe {
            use windows::Win32::System::Com::{
                CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
            };
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .map_err(err)?;
            let mut info = SHELLEXECUTEINFOW {
                cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
                fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
                lpVerb: verb.as_ptr(),
                lpFile: exe.as_ptr(),
                lpParameters: params.as_ptr(),
                nShow: SW_HIDE,
                ..Default::default()
            };
            let started = ShellExecuteExW(&mut info);
            let error = std::io::Error::last_os_error();
            CoUninitialize();
            if started == 0 {
                return Err(if error.raw_os_error() == Some(ERROR_CANCELLED as i32) {
                    "Запуск отменён в Windows.".into()
                } else {
                    format!("Не удалось запустить тест. {}", error)
                });
            }
            Ok(Self {
                events,
                process: handle(info.hProcess)?,
            })
        }
    }
    pub fn advance(&self) {
        unsafe {
            SetEvent(self.events.next.as_raw_handle());
        }
    }
    pub fn response(&self, stop: &AtomicBool) -> Result<bool, String> {
        let start = Instant::now();
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err("Тест отменён".into());
            }
            unsafe {
                match WaitForMultipleObjects(
                    3,
                    [
                        self.events.ok.as_raw_handle(),
                        self.events.fail.as_raw_handle(),
                        self.process.as_raw_handle(),
                    ]
                    .as_ptr(),
                    0,
                    100,
                ) {
                    0 => return Ok(true),
                    1 => return Ok(false),
                    WAIT_TIMEOUT if start.elapsed() < Duration::from_secs(20) => continue,
                    WAIT_TIMEOUT => {
                        return Err("Запуск профиля занял слишком много времени.".into())
                    }
                    _ => {
                        let mut code = 0;
                        GetExitCodeProcess(self.process.as_raw_handle(), &mut code);
                        return Err(match code {
                            2=>"Сначала выключите запущенный Zapret. Тест не останавливает чужие процессы.",
                            3=>"Обнаружена служба Zapret. Стандартный тест с ней несовместим.",
                            4=>"Папка или профили изменились. Проверьте путь в настройках.",
                            5=>"Windows не удалось изолировать тестовый процесс.",
                            _=>"Тестовый процесс неожиданно завершился."
                        }.into());
                    }
                }
            }
        }
    }
    pub fn finish(&self) -> Result<(), String> {
        unsafe {
            let mut code = 0;
            if WaitForSingleObject(self.process.as_raw_handle(), 5000) == WAIT_OBJECT_0
                && GetExitCodeProcess(self.process.as_raw_handle(), &mut code) != 0
                && code == 0
            {
                Ok(())
            } else {
                Err("Не удалось подтвердить остановку тестового процесса.".into())
            }
        }
    }
}

fn launch(dir: &Path, profile: &str) -> Result<OwnedHandle, String> {
    // Use a file name relative to the validated working directory. cmd never
    // interpolates the directory or any data from targets.txt.
    if profile.contains(['%', '"', '\r', '\n', '\\', '/']) {
        return Err("Недопустимое имя профиля".into());
    }
    let exe = wide(&system_exe("cmd.exe").to_string_lossy());
    let mut args = wide(&format!(r#"cmd.exe /d /v:off /s /c ""{profile}.bat"""#));
    let cwd = wide(&dir.to_string_lossy());
    unsafe {
        let job = handle(CreateJobObjectW(null(), null()))?;
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            std::mem::size_of_val(&limits) as u32,
        ) == 0
        {
            return Err("job limits".into());
        }
        let si = STARTUPINFOW {
            cb: std::mem::size_of::<STARTUPINFOW>() as u32,
            dwFlags: STARTF_USESHOWWINDOW,
            wShowWindow: SW_HIDE as u16,
            ..Default::default()
        };
        let mut pi = PROCESS_INFORMATION::default();
        if CreateProcessW(
            exe.as_ptr(),
            args.as_mut_ptr(),
            null(),
            null(),
            0,
            CREATE_SUSPENDED | CREATE_NO_WINDOW,
            null(),
            cwd.as_ptr(),
            &si,
            &mut pi,
        ) == 0
        {
            return Err("cmd".into());
        }
        let proc = handle(pi.hProcess)?;
        let thread = handle(pi.hThread)?;
        if AssignProcessToJobObject(job.as_raw_handle(), proc.as_raw_handle()) == 0
            || ResumeThread(thread.as_raw_handle()) == u32::MAX
        {
            TerminateProcess(proc.as_raw_handle(), 1);
            return Err("job".into());
        }
        Ok(job)
    }
}
pub fn worker(cfg: &system::Config, id: &str) -> u32 {
    let Some((pid, stamp)) = id.split_once('-') else {
        return 1;
    };
    let Ok(pid) = pid.parse::<u32>() else {
        return 1;
    };
    if stamp.parse().ok() != Some(signature(cfg)) || cfg.first_run || cfg.profiles.is_empty() {
        return 4;
    }
    if RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Services\zapret")
        .is_ok()
    {
        return 3;
    }
    let Ok(parent) = handle(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) }) else {
        return 1;
    };
    let Ok(events) = Signals::new(id, false) else {
        return 1;
    };
    env::set_var("NO_UPDATE_CHECK", "1");
    run_profiles(cfg, &events, &parent)
}
fn run_profiles(cfg: &system::Config, events: &Signals, parent: &OwnedHandle) -> u32 {
    let dir = &cfg.folder;
    let idle = || system::process_state(dir, false, Some(null_mut())) == 0;
    let initial = signature(cfg);
    for name in &cfg.profiles {
        if events.stopped(parent, 0) {
            return 1;
        }
        if !idle() {
            return 2;
        }
        if signature(cfg) != initial {
            return 4;
        }
        let Ok(job) = launch(dir, name) else { return 5 };
        let running = || system::process_state(dir, false, Some(job.as_raw_handle())) == 2;
        let begin = Instant::now();
        while !running() && begin.elapsed() < Duration::from_secs(6) {
            if events.stopped(parent, 100) {
                return 1;
            }
        }
        if events.stopped(parent, 300) {
            return 1;
        }
        let ready = running();
        if !events.reply(parent, ready) {
            return 1;
        }
        let valid = ready && running();
        drop(job);
        let end = Instant::now();
        while !idle() && end.elapsed() < Duration::from_secs(3) {
            if events.stopped(parent, 60) {
                return 1;
            }
        }
        if !idle() {
            return 2;
        }
        if !events.reply(parent, valid) {
            return 1;
        }
    }
    0
}

#[test]
fn isolated_batch_and_cancellation() {
    // Exercise the real job and event protocol with a loopback-only ping stub.
    let id = format!("fixture-{}", std::process::id());
    let home = env::temp_dir().join(format!("Glass Test {id}"));
    let folder = home.join("Папка теста");
    fs::create_dir_all(folder.join("bin")).unwrap();
    let stub = folder.join(r"bin\winws2.exe");
    fs::copy(system_exe("ping.exe"), &stub).unwrap();
    let file = folder.join("general (ALT2).bat");
    fs::write(
        &file,
        r#"@start "" /b "bin\winws2.exe" -n 40 127.0.0.1 >nul"#,
    )
    .unwrap();
    fs::write(
        home.join("paths.txt"),
        format!("{}\r\nC:\\vpn.exe", folder.display()),
    )
    .unwrap();
    let cfg = system::Config::load(home.clone());
    if system::process_state(&folder, false, Some(null_mut())) == 0 {
        for cancel in [false, true] {
            let events = Signals::new(&id, true).unwrap();
            let remote = Signals::new(&id, false).unwrap();
            let parent =
                handle(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, std::process::id()) }).unwrap();
            thread::scope(|scope| {
                let th = scope.spawn(|| run_profiles(&cfg, &remote, &parent));
                let received = unsafe { WaitForSingleObject(events.ok.as_raw_handle(), 9000) };
                unsafe {
                    if cancel || received != 0 {
                        SetEvent(events.stop.as_raw_handle());
                    } else {
                        SetEvent(events.next.as_raw_handle());
                        let done = WaitForSingleObject(events.ok.as_raw_handle(), 5000);
                        SetEvent(events.next.as_raw_handle());
                        assert_eq!(done, 0);
                    }
                }
                let status = th.join().unwrap();
                assert_eq!((received, status), (0, cancel as u32));
            });
            for _ in 0..50 {
                if system::state(&folder, false) == 0 {
                    break;
                }
                thread::sleep(Duration::from_millis(50))
            }
            assert_eq!(system::state(&folder, false), 0);
        }
    }
    fs::remove_file(file).unwrap();
    fs::remove_file(stub).unwrap();
    fs::remove_file(home.join("paths.txt")).unwrap();
    for dir in [folder.join("bin"), folder, home] {
        fs::remove_dir(dir).unwrap()
    }
}
