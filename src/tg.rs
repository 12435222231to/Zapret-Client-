use std::{
    env,
    io::{BufRead, BufReader},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::mpsc::{channel, Receiver},
    thread,
    time::{Duration, Instant},
};

pub struct Proxy {
    child: Child,
    ready: Receiver<u16>,
    pub port: Option<u16>,
    pub stopping: bool,
    deadline: Instant,
}

impl Proxy {
    pub fn start() -> Result<Self, String> {
        let path = env::current_exe()
            .map_err(super::err)?
            .with_file_name("GlassProxy")
            .join("GlassProxy.exe");
        let mut child = Command::new(path)
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| {
                "Не удалось запустить GlassProxy. Проверьте папку GlassProxy рядом с клиентом."
            })?;
        let out = child.stdout.take().unwrap();
        let (tx, ready) = channel();
        thread::spawn(move || {
            let mut line = String::new();
            if BufReader::new(out).read_line(&mut line).is_ok() {
                if let Ok(port) = line.trim().parse::<u16>() {
                    let _ = tx.send(port);
                }
            }
        });
        Ok(Self {
            child,
            ready,
            port: None,
            stopping: false,
            deadline: Instant::now() + Duration::from_secs(25),
        })
    }
    pub fn stop(&mut self) {
        self.child.stdin.take();
        self.stopping = true;
        self.deadline = Instant::now() + Duration::from_secs(5);
    }
    pub fn finished(&mut self, error: &mut String) -> bool {
        if let Ok(Some(status)) = self.child.try_wait() {
            if !self.stopping {
                *error = match status.code() {
                    Some(10) => "Проверьте настройки в %APPDATA%\\TgWsProxy\\config.json.",
                    Some(11) => {
                        "Порт недоступен. Закройте другой TG WS Proxy в трее и повторите запуск."
                    }
                    _ => "Модуль TG WS Proxy завершил работу.",
                }
                .into();
            }
            return true;
        }
        if let Ok(port) = self.ready.try_recv() {
            self.port = Some(port);
        }
        if (self.stopping || self.port.is_none()) && Instant::now() >= self.deadline {
            if !self.stopping {
                *error = "TG WS Proxy не успел запуститься.".into();
                self.stop();
            } else {
                let _ = self.child.kill();
            }
        }
        false
    }
}
impl Drop for Proxy {
    fn drop(&mut self) {
        self.child.stdin.take();
    }
}
