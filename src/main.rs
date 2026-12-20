#![windows_subsystem = "windows"]
mod discord;
mod bench;
mod browser;
mod cloud;
mod system;
mod tg;
use serde_json::{json, Value};
use std::{
    env, fs,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use system::wide;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::{LibraryLoader::*, Threading::*},
    UI::{
        HiDpi::*,
        Input::KeyboardAndMouse::*,
        Shell::{
            Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
            NOTIFYICONDATAW,
        },
        WindowsAndMessaging::*,
    },
};
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
const WAKE: u32 = WM_APP + 10;

const TRAY: u32 = WM_APP + 11;
const SHOW: u32 = WM_APP + 12;
const HIDE: u32 = WM_APP + 13;
type Any<T> = Result<T, Box<dyn std::error::Error>>;
unsafe extern "system" fn procedure(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_CLOSE => {
            DestroyWindow(h);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        WM_SIZE if w == SIZE_MINIMIZED as usize => {
            PostMessageW(h, HIDE, 0, 0);
            0
        }
        TRAY => {
            match l as u32 {
                WM_LBUTTONUP => {
                    PostMessageW(h, SHOW, 0, 0);
                }
                WM_RBUTTONUP => {
                    let mut pt = POINT::default();
                    GetCursorPos(&mut pt);
                    let menu = CreatePopupMenu();
                    AppendMenuW(menu, MF_STRING, 1, wide("Открыть панель").as_ptr());
                    AppendMenuW(menu, MF_STRING, 2, wide("Настройки").as_ptr());
                    AppendMenuW(menu, MF_SEPARATOR, 0, null());
                    AppendMenuW(menu, MF_STRING, 3, wide("Выход").as_ptr());
                    SetForegroundWindow(h);
                    let item = TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        pt.x,
                        pt.y,
                        0,
                        h,
                        null(),
                    );
                    DestroyMenu(menu);
                    match item {
                        1 | 2 => {
                            PostMessageW(h, SHOW, (item == 2) as usize, 0);
                        }
                        3 => {
                            PostMessageW(h, WM_CLOSE, 0, 0);
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
            0
        }
        _ => DefWindowProcW(h, msg, w, l),
    }
}
struct Tray {
    data: NOTIFYICONDATAW,
    last: String,
}
impl Tray {
    unsafe fn new(hwnd: HWND, icon: HICON) -> Self {
        let mut this = Self {
            data: NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: TRAY,
                hIcon: icon,
                ..Default::default()
            },
            last: String::new(),
        };
        this.update("Zapret Glass".into());
        this
    }
    fn update(&mut self, s: String) {
        if self.last == s {
            return;
        }
        self.data.szTip = [0; 128];
        for (a, b) in self.data.szTip.iter_mut().take(127).zip(s.encode_utf16()) {
            *a = b
        }
        unsafe {
            if Shell_NotifyIconW(
                if self.last.is_empty() {
                    NIM_ADD
                } else {
                    NIM_MODIFY
                },
                &self.data,
            ) != 0
            {
                self.last = s
            } else {
                self.last.clear()
            }
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.data);
        }
    }
}
struct Panel {
    cfg: system::Config,
    bench: bench::Test,
    web: browser::Browser,
    hwnd: HWND,
    tray: Tray,
    cf: cloud::Cloud,
    tg: Option<tg::Proxy>,
    sender: mpsc::Sender<cloud::Reply>,
    pending: i32,
    deadline: Instant,
    startup: bool,
    blocked: bool,
    visible: bool,
    cache_job: Option<std::thread::JoinHandle<Value>>,
    ready: bool,
    last: String,
    error: String,
    test: bool,
}
impl Panel {
    fn show(&mut self, settings: bool) {
        unsafe {
            self.visible = true;
            ShowWindow(self.hwnd, SW_RESTORE);
            self.web.show(true);
            if !self.test {
                SetForegroundWindow(self.hwnd);
            }
            self.web.send(if settings {
                "\"open-settings\""
            } else {
                "\"open-panel\""
            });
            self.cf.next = None;
        }
    }
    fn hide(&mut self) {
        unsafe {
            if self.tray.last.is_empty() {
                return;
            }
            self.visible = false;
            self.web.show(false);
            ShowWindow(self.hwnd, SW_HIDE);
        }
    }
    fn update(&mut self) {
        if self.cache_job.as_ref().is_some_and(|job| job.is_finished()) {
            let result=self.cache_job.take().unwrap().join().unwrap_or(json!({"stage":"failed"}));
            self.web.send(&json!({"discordCache":result}).to_string());
        }
        if let Err(e) = self.bench.poll(&mut self.cfg) {
            self.error = e
        }
        let state = system::state(&self.cfg.folder, false);
        if self.pending >= 0 {
            if state == self.pending {
                self.pending = -1
            } else if Instant::now() > self.deadline {
                self.pending = -1;
                self.error = "Состояние Zapret не изменилось. Проверьте запуск профиля.".into()
            }
        }
        if self
            .tg
            .as_mut()
            .is_some_and(|p| p.finished(&mut self.error))
        {
            self.tg = None;
        }
        let tg_state = match &self.tg {
            None => "off",
            Some(p) if p.stopping => "stopping",
            Some(p) if p.port.is_some() => "on",
            _ => "starting",
        };
        self.cf.tick();
        if !self.cf.reading && self.cf.next.is_none_or(|t| t <= Instant::now()) {
            self.cf.request("", &self.sender)
        }
        let cf = &self.cf;
        let zap = if self.bench.busy() {
            "Проверка профилей"
        } else {
            match self.pending {
                2 => "Запуск…",
                0 => "Остановка…",
                _ => match state {
                    2 => "Zapret включён",
                    0 => "Zapret выключен",
                    _ => "Статус неизвестен",
                },
            }
        };
        self.tray
            .update(format!("Zapret Glass • {zap}\nCloudflare • {}", cf.status));
        if !self.ready {
            return;
        }
        let cfg = &self.cfg;
        let mut name = cfg
            .vpn
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if name.eq_ignore_ascii_case("incy") {
            name = "INCY".into()
        }
        let msg=json!({"bench":self.bench.state,"report":self.bench.report,"firstRun":cfg.first_run,"vpnFound":cfg.first_run&&cfg.vpn.is_file(),"state":state,"pending":self.pending,"profiles":cfg.profiles,"selected":cfg.selected,"error":self.error,
 "tgState":tg_state,"tgPort":self.tg.as_ref().and_then(|p| p.port),
 "folder":cfg.folder,"vpn":cfg.vpn,"vpnName":name,"version":cfg.version,"startup":self.startup,"blocked":self.blocked,
 "cfAvailable":cf.available,"cfBusy":cf.busy,"cfConnected":cf.connected,"cfMode":cf.mode,"cfStatus":cf.status,"cfAllowed":cf.allowed,"cfActive":cf.active,"cfTone":cf.tone,"cfNote":cf.note}).to_string();
        if msg != self.last {
            self.web.send(&msg);
            self.last = msg
        }
    }
    fn command(&mut self, cmd: &str) -> Result<(), String> {
        match cmd {
            "discord:clear" if !self.cfg.first_run => {
                // Preview tests inject results without touching the user's Discord.
                if self.test {
                    return Ok(());
                }
                if self.cache_job.is_none() {
                    self.cache_job = Some(discord::start());
                }
                return Ok(());
            }
            "ready" => {
                self.ready = true;
                self.last.clear();
                return Ok(());
            }
            "close" | "min" => {
                self.hide();
                return Ok(());
            }
            "drag" => {
                unsafe {
                    ReleaseCapture();
                    SendMessageW(self.hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                }
                return Ok(());
            }
            _ => {}
        }
        self.error.clear();
        if self.cfg.first_run {
            match cmd {
                "finishSetup" => return self.cfg.finish_setup(),
                "later" => {
                    self.cfg = system::Config::load(self.cfg.home.clone());
                    self.cfg.first_run = false;
                    return Ok(());
                }
                "pickZap" | "pickVpn" | "dismiss" => {}
                _ => return Ok(()),
            }
        }
        if self.bench.busy() {
            if cmd == "bench:cancel" {
                self.bench.cancel()
            }
            return Ok(());
        }
        if cmd == "bench:close" {
            self.bench.state = Value::Null;
            return Ok(());
        }
        if self.test {
            return Ok(());
        }
        let off = || self.pending < 0 && system::state(&self.cfg.folder, false) == 0;
        match cmd {
            "bench:start" if off() && !self.cf.busy => self.bench.start(&mut self.cfg)?,
            "bench:start" => {
                return Err(
                    "Перед тестом выключите Zapret и дождитесь завершения переключений.".into(),
                )
            }
            "cf:on" | "cf:off" | "cf:doh" | "cf:warp" => self.cf.request(cmd, &self.sender),
            "pickZap" | "pickVpn" => {
                let zap = cmd == "pickZap";
                if zap && !off() {
                    return Err("Сначала выключите Zapret.".into());
                }
                self.cfg.pick(self.hwnd, zap)?;
                self.bench = bench::Test::load(&self.cfg);
            }
            "startupOn" | "startupOff" => {
                system::set_startup(cmd == "startupOn")?;
                (self.startup, self.blocked) = system::startup();
            }
            "startupSettings" => {
                system::launch(self.hwnd, Path::new("ms-settings:startupapps"), "", false)?
            }
            "tg:on" if self.tg.is_none() => self.tg = Some(tg::Proxy::start()?),
            "tg:off" => {
                if let Some(p) = &mut self.tg {
                    p.stop();
                }
            }
            "vpn" => {
                if !self.cfg.vpn.is_file() {
                    return Err("Приложение VPN не найдено. Проверьте папку в настройках.".into());
                }
                system::launch(self.hwnd, &self.cfg.vpn, "", false)?
            }
            "start" if off() => {
                let file = self.cfg.folder.join(format!("{}.bat", self.cfg.selected));
                if !self.cfg.profiles.contains(&self.cfg.selected)
                    || !file.is_file()
                    || !self.cfg.folder.join(r"bin\winws2.exe").is_file()
                {
                    return Err("Проверьте папку Zapret в настройках.".into());
                }
                system::launch(self.hwnd, &file, "", true)?;
                self.pending = 2;
                self.deadline = Instant::now() + Duration::from_secs(15)
            }
            "stop" if self.pending < 0 && system::state(&self.cfg.folder, false) == 2 => {
                system::launch(self.hwnd, &env::current_exe().map_err(err)?, "--stop", true)?;
                self.pending = 0;
                self.deadline = Instant::now() + Duration::from_secs(15)
            }
            _ if cmd.starts_with("profile:") && off() => self.cfg.save_profile(&cmd[8..])?,
            _ => {}
        }
        Ok(())
    }
}

unsafe fn run(test: bool) -> Any<()> {
    let home = if test {
        env::current_dir()?.join("test-rust")
    } else {
        PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA")?).join("ZapretPanel")
    };
    let setup_test = test && env::args().any(|a| a == "--setup");
    let cache_test = test && !setup_test && env::args().any(|a| a == "--cache-ui");
    let home = if setup_test {
        home.join(format!("setup-{}", std::process::id()))
    } else {
        home
    };
    let mut cfg = system::Config::load(home.clone());
    if !test && env::args().nth(1).as_deref() == Some("--profile-test") {
        std::process::exit(bench::worker(&cfg, &env::args().nth(2).unwrap_or_default()) as i32)
    }
    if test && !setup_test {
        cfg.first_run = false;
    }
    if !test && env::args().nth(1).as_deref() == Some("--stop") {
        if system::state(&cfg.folder, true) != 2 {
            std::process::exit(1)
        }
        return Ok(());
    }
    let key = wide(if test {
        r"Local\ZapretGlass.Rust.Test"
    } else {
        r"Local\ZapretGlass.Rust.Panel"
    });
    SetLastError(0);
    let event = CreateEventW(null(), 0, 0, key.as_ptr());
    if event.is_null() {
        return Err(std::io::Error::last_os_error().into());
    }
    if GetLastError() == ERROR_ALREADY_EXISTS {
        SetEvent(event);
        CloseHandle(event);
        return Ok(());
    }
    fs::create_dir_all(&home)?;
    SetProcessDPIAware();
    windows::Win32::System::Com::CoInitializeEx(
        None,
        windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
    )
    .ok()?;
    let instance = GetModuleHandleW(null());
    let icon = LoadIconW(instance, 1usize as _);
    let name = wide("ZapretGlassNative");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: instance,
        hIcon: icon,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: GetStockObject(BLACK_BRUSH) as _,
        lpszClassName: name.as_ptr(),
        ..Default::default()
    };
    if RegisterClassW(&wc) == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let mut area = RECT::default();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
    let dpi = GetDpiForSystem() as i32;
    let (w, h) = (
        if test {
            460
        } else {
            (460 * dpi / 96).min(area.right - area.left)
        },
        if test {
            752
        } else {
            (752 * dpi / 96).min(area.bottom - area.top - 12)
        },
    );
    let x = if test {
        -5000
    } else {
        (area.right + area.left - w) / 2
    };
    let hwnd = CreateWindowExW(
        if test {
            WS_EX_TOOLWINDOW
        } else {
            WS_EX_APPWINDOW
        },
        name.as_ptr(),
        wide("Zapret").as_ptr(),
        WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU,
        x,
        (area.bottom + area.top - h) / 2,
        w,
        h,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if hwnd.is_null() || icon.is_null() {
        return Err(std::io::Error::last_os_error().into());
    }
    DwmSetWindowAttribute(hwnd, 33, (&2i32 as *const i32).cast(), 4);
    let (send, commands) = mpsc::channel();
    let web = browser::create(hwnd, &home, w, h, send)?;
    let tray = Tray::new(hwnd, icon);
    let (sender, results) = mpsc::channel();
    let (startup, blocked) = system::startup();
    let error = if !cfg.first_run && cfg.profiles.is_empty() {
        "В настройках выберите папку Zapret с профилями general и файлом bin\\winws2.exe.".into()
    } else {
        String::new()
    };
    let mut app = Panel {
        bench: bench::Test::load(&cfg),
        cfg,
        web,
        hwnd,
        tray,
        cf: Default::default(),
        tg: None,
        sender,
        pending: -1,
        deadline: Instant::now(),
        startup,
        blocked,
        cache_job: None,
        ready: false,
        visible: true,
        last: String::new(),
        error,
        test,
    };
    ShowWindow(hwnd, SW_SHOW);
    let explorer = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
    SetTimer(hwnd, 1, 200, None);
    let mut msg = MSG::default();
    let mut next = Instant::now();
    let begin = Instant::now();
    let mut step = 0;
    let mut check = begin;
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        let mut dirty = false;
        if msg.hwnd == hwnd {
            match msg.message {
                SHOW => {
                    app.show(msg.wParam == 1);
                    dirty = true
                }
                HIDE => app.hide(),
                m if m == explorer => {
                    app.tray.last.clear();
                    dirty = true
                }
                _ => {}
            }
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
        if IsWindow(hwnd) == 0 {
            break;
        }
        if WaitForSingleObject(event, 0) == WAIT_OBJECT_0 {
            app.show(false);
            dirty = true
        }
        for command in commands.try_iter() {
            if let Err(e) = app.command(&command) {
                app.error = e
            }
            dirty = true
        }
        for reply in results.try_iter() {
            if let Some(e) = app.cf.finish(reply, app.visible) {
                app.error = e
            }
            dirty = true
        }
        if dirty || Instant::now() >= next {
            (app.startup, app.blocked) = system::startup();
            app.update();
            next = Instant::now()
                + Duration::from_millis(if app.bench.busy() {
                    200
                } else if app.visible {
                    800
                } else {
                    2500
                });
        }
        if test {
            if begin.elapsed().as_secs() > 80 {
                return Err("Test timed out".into());
            }
            if setup_test && app.ready && check <= Instant::now() {
                match step {
                    0 => {
                        if !app.cfg.first_run {
                            return Err("Expected first run".into());
                        }
                    }
                    1 => {
                        app.web.capture(&home.join("setup.png"))?;
                        app.web
                            .script("document.querySelector('#finish-setup').click()")
                    }
                    2 => {
                        if app.cfg.first_run || system::Config::load(home.clone()).first_run {
                            return Err("Setup not saved".into());
                        }
                        app.web.capture(&home.join("saved.png"))?;
                        app.web.script("location.reload()")
                    }
                    3 => {
                        app.web.capture(&home.join("reopened.png"))?;
                        break;
                    }
                    _ => {}
                }
                step += 1;
                check = Instant::now() + Duration::from_millis(1700);
            }
            if cache_test && app.ready && check <= Instant::now() {
                if (2..=5).contains(&step) {
                    app.web.capture(&home.join(format!("cache-{}.png", step - 1)))?;
                }
                match step {
                    0 => app.web.script("setTimeout(()=>document.querySelector('.discordBtn').click(),700)"),
                    1..=4 => {
                        let time = [0, 820, 1075, 1920][step - 1];
                        app.web.script(&format!(
                            "{{const a=document.querySelector('.cacheFill').getAnimations()[0]; a.pause(); a.currentTime={time};}}"
                        ));
                    }
                    5 => app.web.send(&json!({"discordCache":{"stage":"done","bytes":1234567}}).to_string()),
                    6 => {
                        app.web.capture(&home.join("cache-done.png"))?;
                        break;
                    }
                    _ => unreachable!(),
                }
                step += 1;
                check = Instant::now() + Duration::from_millis(if step == 1 { 1450 } else { 560 });
                continue;
            }
            if !cache_test && !setup_test && app.ready && check <= Instant::now() {
                match step {
                    0 => {
                        app.web.script("localStorage.removeItem('profileAccent');localStorage.setItem('background','black');location.reload()");
                        if app.tray.last.is_empty() {
                            return Err("Tray missing".into());
                        }
                    }
                    1 => {
                        app.web.capture(&home.join("preview.png"))?;
                        app.web
                            .script("document.querySelector('#close-to-tray').click()")
                    }
                    2 => {
                        if app.visible || IsWindowVisible(hwnd) != 0 {
                            return Err("Close failed".into());
                        }
                        app.show(true)
                    }
                    3 => {
                        app.web.capture(&home.join("settings.png"))?;
                        app.web.script(
                            "document.querySelector('.swatches input[value=white]').click();document.querySelector('[name=profileAccent][value=plum]').click()",
                        )
                    }
                    4 => {
                        app.web.capture(&home.join("light.png"))?;
                        app.show(false)
                    }
                    5 => app.web.script(
                        "document.querySelector('[aria-label=\"Свернуть в трей\"]').click()",
                    ),
                    6 => {
                        if app.visible {
                            return Err("Min failed".into());
                        }
                        SetEvent(event);
                    }
                    7 => {
                        if !app.visible {
                            return Err("Reopen failed".into());
                        }
                        app.web
                            .script("document.querySelector('[role=combobox]').click()")
                    }
                    8 => {
                        app.web.capture(&home.join("menu.png"))?;
                        fs::write(
                            home.join("report.txt"),
                            format!(
                                "{} profiles, {}, {}",
                                app.cfg.profiles.len(),
                                app.cfg.version,
                                app.tray.last
                            ),
                        )?;
                        if app.cfg.profiles.len() >= 4 {
                            app.web.script("document.querySelector('#options').click();localStorage.setItem('background','black');location.reload()");
                        } else {
                            break;
                        }
                    }
                    9 => {
                        let names = &app.cfg.profiles;
                        let mut rows = json!({});
                        for (i, key) in names.iter().enumerate() {
                            let (ok, tone, grade, note) = match i % 5 {
                                0 => (
                                    30,
                                    "warn",
                                    "Есть проблемы",
                                    "Нет ответа от сервера видео YouTube",
                                ),
                                1 => (
                                    36,
                                    "good",
                                    "Отлично",
                                    "Все доступные проверки HTTP и TLS пройдены",
                                ),
                                2 => (
                                    31,
                                    "warn",
                                    "Есть проблемы",
                                    "Превью YouTube загружается долго (2,1 с)",
                                ),
                                3 => (0, "bad", "Очень плохо", "Ни один HTTP-запрос не прошёл"),
                                _ => (9, "bad", "Плохо", "Не удалось загрузить аватар Discord"),
                            };
                            rows[key] = json!({"ok":ok,"total":36,"ping":if ok==0{0}else{13},"targets":16,"ms":if ok==0{None}else{Some(130+i*12)},"grade":grade,"note":note,"tone":tone});
                        }
                        let n = (names.len() / 2).min(10);
                        app.bench.report = json!({"rows":rows,"winner":names[1],"date":1});
                        for key in &names[n..] {
                            rows.as_object_mut().unwrap().remove(key);
                        }
                        app.bench.state = json!({"active":true,"phase":"measure","index":n,"name":names[n],"targets":16,"checked":10,"rows":rows,"leader":names[1]});
                        app.update();
                    }
                    10 => {
                        app.web.capture(&home.join("progress.png"))?;
                        app.cfg.selected = app.cfg.profiles[1].clone();

                        app.bench.state = json!({"done":true});
                        app.update();
                    }
                    11 => {
                        app.web.capture(&home.join("winner.png"))?;
                    }
                    12 => {
                        app.web.capture(&home.join("results.png"))?;
                        app.web.script("document.querySelector('#options').click()");
                    }
                    13 => {
                        app.web.capture(&home.join("after.png"))?;
                        app.bench.report = Value::Null;
                        app.cfg.selected = app.cfg.profiles[app.cfg.profiles.len() / 3].clone();
                        app.update();
                    }
                    14 => app
                        .web
                        .script("document.querySelector('[role=combobox]').click()"),
                    15 => {
                        app.web.capture(&home.join("menu-dark.png"))?;
                        app.web.script("document.documentElement.dataset.background='gray';document.querySelector('[aria-selected=true]').dispatchEvent(new KeyboardEvent('keydown',{key:'End',bubbles:true}))")
                    }
                    16 => {
                        app.web.capture(&home.join("menu-gray.png"))?;
                        app.web.script("document.querySelector('#options').click();document.documentElement.dataset.background='black'")
                    }
                    17 => app.show(true),
                    18 => app.web.script(
                        "document.querySelector('[name=profileAccent][value=silver]').click()",
                    ),
                    19 => {
                        app.web.capture(&home.join("settings-silver.png"))?;
                        app.web.script("location.reload()")
                    }
                    20 => app
                        .web
                        .script("document.querySelector('[role=combobox]').click()"),
                    21 => {
                        app.web.capture(&home.join("silver.png"))?;
                        app.web.script("document.querySelector('#options').click()")
                    }
                    22 => app.show(true),
                    23 => app.web.script(
                        "document.querySelector('[name=profileAccent][value=graphite]').click()",
                    ),
                    24 => app.show(false),
                    25 => app
                        .web
                        .script("document.querySelector('[role=combobox]').click()"),
                    26 => {
                        app.web.capture(&home.join("graphite.png"))?;
                        break;
                    }
                    _ => {}
                }
                step += 1;
                check = Instant::now()
                    + Duration::from_millis(match step {
                        1 => 2500,
                        10 => 4200,
                        11 => 2250,
                        12 | 21 => 2000,
                        _ => 1100,
                    })
            }
        }
    }
    KillTimer(hwnd, 1);
    drop(app);
    if IsWindow(hwnd) != 0 {
        DestroyWindow(hwnd);
    }
    CloseHandle(event);
    windows::Win32::System::Com::CoUninitialize();
    Ok(())
}
fn main() {
    let test = env::args().nth(1).as_deref() == Some("--test");
    if let Err(e) = unsafe { run(test) } {
        if test {
            eprintln!("{e:?}");
            let _ = fs::write("rust-failure.txt", format!("{e:?}"));
        } else {
            unsafe {
                MessageBoxW(
                    null_mut(),
                    wide(&e.to_string()).as_ptr(),
                    wide("Zapret").as_ptr(),
                    MB_ICONERROR,
                );
            }
        }
        std::process::exit(1)
    }
}

