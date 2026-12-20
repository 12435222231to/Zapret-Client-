use super::*;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

#[derive(Default)]
pub struct Cloud {
    pub mode: String,
    pub status: String,
    pub tone: String,
    pub note: String,
    pub active: bool,
    pub connected: bool,
    pub allowed: bool,
    pub available: bool,
    pub busy: bool,
    pub start: Option<Instant>,
    pub next: Option<Instant>,
    pub reading: bool,
    pub revision: u32,
}
pub struct Snapshot {
    pub raw: Value,
    pub mode: String,
    pub allowed: bool,
}
pub type Reply = (u32, Result<Snapshot, String>, String);
fn cli(args: &str) -> Result<String, String> {
    let exe = PathBuf::from(env::var_os("ProgramFiles").unwrap_or_default())
        .join(r"Cloudflare\Cloudflare WARP\warp-cli.exe");
    if !exe.is_file() {
        return Err("Cloudflare One не найден".into());
    }
    let mut child = Command::new(&exe)
        .current_dir(exe.parent().unwrap())
        .args(args.split_whitespace())
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(err)?;
    let mut out = child.stdout.take().unwrap();
    let reader = thread::spawn(move || {
        let mut buf = String::new();
        out.read_to_string(&mut buf).map(|_| buf)
    });
    let start = Instant::now();
    loop {
        if let Some(exit) = child.try_wait().map_err(err)? {
            if !exit.success() {
                return Err("Проверьте службу и разрешения Cloudflare One".into());
            }
            return reader
                .join()
                .map_err(|_| "Ошибка чтения")?
                .map(|v| v.trim().to_owned())
                .map_err(err);
        }
        if start.elapsed() > Duration::from_millis(5500) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Cloudflare One не отвечает".into());
        }
        thread::sleep(Duration::from_millis(30))
    }
}
fn query(action: &str) -> Result<Snapshot, String> {
    if !action.is_empty() {
        cli(action)?;
        thread::sleep(Duration::from_millis(400))
    }
    let config: Value = serde_json::from_str(&cli("-j settings")?).map_err(err)?;
    let raw = serde_json::from_str(&cli("-j status")?).map_err(err)?;
    Ok(Snapshot {
        raw,
        mode: config["settings"]["operation_mode"]
            .as_str()
            .unwrap_or("")
            .into(),
        allowed: cli("settings mode-switch-allowed").is_ok_and(|s| s == "true"),
    })
}
impl Cloud {
    pub fn request(&mut self, cmd: &str, tx: &mpsc::Sender<Reply>) {
        if self.busy || (cmd.is_empty() && self.reading) || (!cmd.is_empty() && !self.available) {
            return;
        }
        let action = match cmd {
            "" => "",
            "cf:on" => "connect",
            "cf:off" => "disconnect",
            "cf:warp" if self.allowed => "mode warp",
            "cf:doh" if self.allowed => "mode doh",
            _ => return,
        };
        self.revision = self.revision.wrapping_add(1);
        let rev = self.revision;
        self.reading = true;
        self.busy = !action.is_empty();
        if self.busy {
            if cmd == "cf:off" {
                self.active = false;
                self.report("idle", "Отключение…", "")
            } else if cmd == "cf:on" || self.active {
                self.start = Some(Instant::now());
                self.active = true;
                self.connected = false;
                self.tick()
            } else {
                self.report("idle", "Смена режима…", "")
            }
        } else if self.status.is_empty() {
            self.report("idle", "Проверка…", "")
        }
        let send = tx.clone();
        thread::spawn(move || {
            let _ = send.send((rev, query(action), action.into()));
        });
    }
    pub fn finish(&mut self, (rev, result, action): Reply, visible: bool) -> Option<String> {
        if self.revision != rev {
            return None;
        }
        self.busy = false;
        self.reading = false;
        let mut msg = None;
        match result {
            Ok(s) => {
                self.apply(s);
                if action.starts_with("mode ") && action[5..] != self.mode {
                    msg = Some("Cloudflare One не применил выбранный режим.".into())
                }
            }
            Err(e) => {
                self.active = false;
                self.connected = false;
                self.available = false;
                self.mode.clear();
                if e.contains("не найден") {
                    self.report(
                        "unknown",
                        "Не найден",
                        "Проверьте установку Cloudflare One.",
                    )
                } else {
                    self.report(
                        "bad",
                        "Нет ответа",
                        "Не удалось проверить подключение. Перезапустите Cloudflare One.",
                    )
                }
                if !action.is_empty() {
                    msg = Some(format!("Не удалось изменить Cloudflare One. {e}"))
                }
            }
        }
        self.next = Some(
            Instant::now()
                + Duration::from_millis(
                    if !action.is_empty() || self.start.is_some() || self.status.ends_with('…') {
                        1500
                    } else if self.tone == "bad" {
                        4000
                    } else if visible {
                        8000
                    } else {
                        25000
                    },
                ),
        );
        msg
    }
    fn report(&mut self, tone: &str, status: &str, note: &str) {
        self.tone = tone.into();
        self.status = status.into();
        self.note = note.into();
        if !matches!(tone, "waiting" | "slow") {
            self.start = None
        }
    }
    pub fn tick(&mut self) {
        if let Some(start) = self.start {
            let t = start.elapsed().as_secs();
            if t >= 30 {
                self.report(
                    "slow",
                    "Долгий запуск",
                    "Слишком долго запускается. Лучше перезапустить Cloudflare One.",
                )
            } else {
                self.report("waiting", &format!("Запуск • {t} с"), "")
            }
        }
    }
    pub fn apply(&mut self, s: Snapshot) {
        self.available = true;
        self.allowed = s.allowed;
        self.mode = s.mode;
        let status = s.raw["status"].as_str().unwrap_or("");
        let r = &s.raw["reason"];
        let auto = r["SettingsChanged"]["current"]["always_on"].as_bool();
        let reason = r
            .as_str()
            .or_else(|| r.as_object()?.keys().next().map(String::as_str))
            .unwrap_or("");
        let dns = reason == "DNSLookupFailed" || r["ConnectivityCheckFailed"] == "DNSLookupFailed";
        self.connected = status == "Connected";
        self.active = self.connected || matches!(status, "Connecting" | "Reconnecting");
        match status {
            "Paused" => self.report("idle", "На паузе", ""),
            "Disconnecting" => self.report("idle", "Отключение…", ""),
            "Disconnected"
                if auto == Some(false) || matches!(reason, "UserDisconnected" | "Manual") =>
            {
                self.report("idle", "Отключено", "")
            }
            _ if dns
                || matches!(
                    reason,
                    "ConnectivityCheckFailed" | "NetworkUnhealthy" | "NetworkDegraded"
                )
                || matches!(status, "Error" | "Unable" | "Failed") =>
            {
                self.active = self.connected || auto == Some(true);
                self.connected = false;
                self.report(
                    "bad",
                    "Не работает",
                    if dns {
                        "Ошибка DNS. Попробуйте перезапустить Cloudflare One."
                    } else {
                        "Попробуйте перезапустить Cloudflare One."
                    },
                )
            }
            "Connected" => self.report("online", "Работает", ""),
            _ if self.active
                || matches!(status, "Initializing" | "Starting")
                || (status == "Disconnected" && (self.start.is_some() || auto == Some(true))) =>
            {
                self.active = true;
                self.start.get_or_insert_with(Instant::now);
                self.tick()
            }
            "Disconnected" => self.report("idle", "Отключено", ""),
            _ => self.report(
                "unknown",
                "Нет данных",
                "Проверьте состояние в Cloudflare One.",
            ),
        }
    }
}
#[test]
fn cloud_health() {
    let mut c = Cloud::default();
    let snap = |raw| Snapshot {
        raw,
        mode: "doh".into(),
        allowed: true,
    };
    c.apply(snap(json!({"status":"Connecting"})));
    assert_eq!(c.tone, "waiting");
    c.start = Some(Instant::now() - Duration::from_secs(31));
    c.tick();
    assert_eq!(c.tone, "slow");
    c.apply(snap(
        json!({"status":"Unable","reason":{"ConnectivityCheckFailed":"DNSLookupFailed"}}),
    ));
    assert!(c.note.contains("DNS"));
    c.apply(snap(
        json!({"status":"Connected","reason":"NetworkHealthy"}),
    ));
    assert_eq!(c.tone, "online");
    c.apply(snap(json!({"status":"Disconnected","reason":{"SettingsChanged":{"current":{"always_on":false}}}})));
    assert_eq!(c.tone, "idle")
}
