use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{SystemTime, UNIX_EPOCH};
mod probes;
mod runner;
pub use runner::worker;

fn system_exe(name: &str) -> PathBuf {
    let mut path = [0u16; 32768];
    let len = unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
            path.as_mut_ptr(),
            path.len() as u32,
        )
    };
    PathBuf::from(String::from_utf16_lossy(&path[..len as usize])).join(name)
}
// Invalidate saved measurements after a folder, target, binary or profile change.
fn signature(cfg: &system::Config) -> u64 {
    let mut h = DefaultHasher::new();
    cfg.folder.hash(&mut h);
    for file in cfg
        .profiles
        .iter()
        .map(|n| format!("{n}.bat"))
        .chain([r"utils\targets.txt", r"bin\winws2.exe", "service.bat"].map(String::from))
    {
        file.hash(&mut h);
        if let Ok(meta) = cfg.folder.join(file).metadata() {
            meta.len().hash(&mut h);
            meta.modified().ok().hash(&mut h);
        }
    }
    h.finish()
}
fn best<'a>(profiles: &'a [String], rows: &Value, selected: &str) -> Option<&'a String> {
    profiles
        .iter()
        .filter(|n| rows[*n]["ok"].as_u64().unwrap_or(0) > 0)
        .max_by_key(|name| {
            let row = &rows[*name];
            let val = |k: &str| row[k].as_u64().unwrap_or(0);
            (
                val("ok"),
                val("ping"),
                val("images"),
                std::cmp::Reverse(val("slow")),
                std::cmp::Reverse(val("ms")),
                *name == selected,
            )
        })
}
struct Task {
    stop: Arc<AtomicBool>,
    updates: mpsc::Receiver<Value>,
    thread: thread::JoinHandle<Result<Value, String>>,
    stamp: u64,
}
fn perform(
    folder: PathBuf,
    profiles: Vec<String>,
    selected: String,
    stamp: u64,
    stop: &AtomicBool,
    tx: mpsc::Sender<Value>,
) -> Result<Value, String> {
    let list = probes::targets(&folder)?;
    let runner = runner::Runner::start(stamp)?;
    let mut rows = json!({});
    for (i, name) in profiles.iter().enumerate() {
        let leader = best(&profiles, &rows, &selected);
        let update = |phase: &str, count: usize| {
            let _=tx.send(json!({"active":true,"phase":phase,"name":name,"index":i,"checked":count,"targets":list.len(),"rows":rows,"leader":leader}));
        };
        update("launch", 0);
        let ready = runner.response(stop)?;
        let result = if ready {
            update("measure", 0);
            Some(probes::check(&list, stop, |n| update("measure", n)))
        } else {
            None
        };
        if stop.load(Ordering::Relaxed) {
            return Err("Тест отменён".into());
        }
        runner.advance();
        let valid = runner.response(stop)?;
        rows[name]=result.filter(|_|valid).unwrap_or_else(||json!({"grade":if ready{"Остановился"}else{"Не запустился"},"tone":"bad","note":"Нет замеров сети"}));
        runner.advance();
    }
    runner.finish()?;
    Ok(rows)
}

#[derive(Default)]
pub struct Test {
    task: Option<Task>,
    pub state: Value,
    pub report: Value,
}
impl Test {
    pub fn load(cfg: &system::Config) -> Self {
        let report = fs::read(cfg.home.join("test-report.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .filter(|v| v["signature"] == signature(cfg).to_string() && v["rows"].is_object())
            .unwrap_or_default();
        Self {
            report,
            task: None,
            state: Value::Null,
        }
    }
    pub fn busy(&self) -> bool {
        self.task.is_some()
    }
    pub fn start(&mut self, cfg: &mut system::Config) -> Result<(), String> {
        cfg.refresh();
        if self.busy() || cfg.profiles.is_empty() {
            return Err("Проверьте папку Zapret в настройках.".into());
        }
        if system::Config::load(cfg.home.clone()).first_run {
            return Err("Сохраните папку Zapret в настройках перед проверкой.".into());
        }
        *self = Self::load(cfg);
        let stamp = signature(cfg);
        let folder = cfg.folder.clone();
        let profiles = cfg.profiles.clone();
        let selected = cfg.selected.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let (tx, updates) = mpsc::channel();
        let thread = thread::spawn(move || perform(folder, profiles, selected, stamp, &flag, tx));
        self.task = Some(Task {
            stop,
            updates,
            thread,
            stamp,
        });
        self.state = json!({"active":true,"phase":"admin","index":0});
        Ok(())
    }
    pub fn cancel(&mut self) {
        if let Some(t) = &self.task {
            t.stop.store(true, Ordering::Relaxed);
            self.state["phase"] = json!("cancel")
        }
    }
    pub fn poll(&mut self, cfg: &mut system::Config) -> Result<(), String> {
        let Some(t) = &self.task else { return Ok(()) };
        if !t.stop.load(Ordering::Relaxed) {
            if let Some(state) = t.updates.try_iter().last() {
                self.state = state
            }
        }
        if !t.thread.is_finished() {
            return Ok(());
        }
        let t = self.task.take().unwrap();
        self.state = Value::Null;
        let result = t.thread.join().map_err(|_| "Ошибка во время проверки")?;
        if t.stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        let rows = result?;
        cfg.refresh();
        if t.stamp != signature(cfg) {
            self.report = Value::Null;
            return Err("Профили изменились во время теста. Запустите проверку снова.".into());
        }
        let winner = best(&cfg.profiles, &rows, &cfg.selected).cloned();
        if let Some(name) = &winner {
            cfg.save_profile(name)?
        }
        self.report = json!({"signature":t.stamp.to_string(),"winner":winner,"rows":rows,"date":SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()});
        self.state = json!({"done":true});
        let tmp = cfg.home.join("test-report.tmp");
        fs::write(&tmp, self.report.to_string())
            .and_then(|_| fs::rename(tmp, cfg.home.join("test-report.json")))
            .map_err(|_| "Не удалось сохранить отчёт на диск.".into())
    }
}
impl Drop for Test {
    fn drop(&mut self) {
        self.cancel()
    }
}
#[test]
fn ranking() {
    let profiles = ["A", "B", "C"].map(String::from);
    let mut r = json!({"A":{"ok":3,"ping":1,"ms":200},"B":{"ok":2,"ping":4,"ms":30},"C":{"ok":3,"ping":1,"ms":110}});
    assert_eq!(best(&profiles, &r, "A"), Some(&profiles[2]));
    r["A"]["ping"] = json!(2);
    assert_eq!(best(&profiles, &r, "C"), Some(&profiles[0]));
    assert_eq!(best(&profiles, &json!({"B":{"ok":0,"ping":9}}), "C"), None);
}

#[test]
fn report_reload_cancel_and_invalidate() {
    let home = env::temp_dir().join(format!("GlassReport-{}", std::process::id()));
    let dir = home.join("Папка теста");
    fs::create_dir(&home).unwrap();
    fs::create_dir_all(dir.join("bin")).unwrap();
    let files = [
        r"bin\winws2.exe",
        "general (ALT1).bat",
        "general (ALT2).bat",
    ];
    for name in files {
        fs::write(dir.join(name), "").unwrap()
    }
    fs::write(
        home.join("paths.txt"),
        format!("{}\r\nC:\\vpn.exe", dir.display()),
    )
    .unwrap();
    let mut cfg = system::Config::load(home.clone());
    let mut test = Test::load(&cfg);
    for cancel in [false, true] {
        let rows = json!({"general (ALT1)":{"ok":if cancel{9}else{0}},"general (ALT2)":{"ok":3}});
        test.task = Some(Task {
            stop: Arc::new(AtomicBool::new(false)),
            updates: mpsc::channel().1,
            thread: thread::spawn(move || Ok(rows)),
            stamp: signature(&cfg),
        });
        if cancel {
            test.cancel()
        }
        while test.busy() {
            test.poll(&mut cfg).unwrap();
            thread::yield_now()
        }
        assert_eq!(cfg.selected, "general (ALT2)");
        assert_eq!(test.report["winner"], cfg.selected);
        assert_eq!(Test::load(&cfg).report, test.report);
        assert_eq!(system::Config::load(home.clone()).selected, cfg.selected);
    }
    fs::write(dir.join(files[1]), "rem changed").unwrap();
    assert_eq!(Test::load(&cfg).report, Value::Null);
    for name in files {
        fs::remove_file(dir.join(name)).unwrap()
    }
    for name in ["paths.txt", "profile.txt", "test-report.json"] {
        fs::remove_file(home.join(name)).unwrap()
    }
    for folder in [dir.join("bin"), dir, home] {
        fs::remove_dir(folder).unwrap()
    }
}
