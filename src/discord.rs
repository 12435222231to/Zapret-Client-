use serde_json::{json, Value};
use std::{
    env, fs, io,
    os::windows::{fs::MetadataExt, process::CommandExt},
    path::Path,
    process::Command,
};

fn clean(path: &Path, root: bool, total: &mut u64) -> io::Result<()> {
    let m = match fs::symlink_metadata(path) {
        Err(e) if root && e.kind() == io::ErrorKind::NotFound => return Ok(()),
        r => r?,
    };
    if m.file_attributes() & 0x400 != 0 || (root && !m.is_dir()) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    if m.is_dir() {
        for f in fs::read_dir(path)? {
            clean(&f?.path(), false, total)?;
        }
        if !root {
            fs::remove_dir(path)?;
        }
    } else {
        fs::remove_file(path)?;
        *total += m.len();
    }
    Ok(())
}
fn purge(base: &Path, total: &mut u64) -> io::Result<()> {
    match fs::symlink_metadata(base) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Ok(ref m) if m.file_attributes() & 0x400 != 0 => {
            return Err(io::ErrorKind::PermissionDenied.into())
        }
        Err(e) => return Err(e),
        _ => (),
    }
    for name in ["Cache", "Code Cache", "GPUCache"] {
        clean(&base.join(name), true, total)?;
    }
    Ok(())
}
fn run() -> Option<Value> {
    let base = env::var_os("APPDATA")
        .map(std::path::PathBuf::from)?
        .join("discord");
    let updater = std::path::PathBuf::from(env::var_os("LOCALAPPDATA")?).join("Discord/Update.exe");
    let ps = std::path::PathBuf::from(env::var_os("SystemRoot")?)
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let script = r#"
 $ErrorActionPreference='Stop'
 $session=[Diagnostics.Process]::GetCurrentProcess().SessionId
 $dir=Join-Path $env:LOCALAPPDATA Discord
 for($attempt=0; $attempt -le 3; $attempt++){
   $apps=@([Diagnostics.Process]::GetProcessesByName('Discord') | Where-Object {$_.SessionId -eq $session})
   if(!$apps.Count){if($attempt -eq 0){exit 0}; exit 20}
   if($attempt -eq 3){exit 12}
   if(!(Test-Path -LiteralPath (Join-Path $dir Update.exe) -PathType Leaf)){exit 11}
   foreach($p in $apps){
     if($p.HasExited){continue}
     $path=$p.MainModule.FileName
     if(!$path -or [IO.Path]::GetFileName($path) -ne 'Discord.exe'){exit 11}
     $folder=[IO.Path]::GetDirectoryName($path)
     if([IO.Path]::GetDirectoryName($folder) -ne $dir -or [IO.Path]::GetFileName($folder) -notlike 'app-*'){exit 11}
   }
   foreach($p in $apps){
     if(!$p.HasExited){try{$p.Kill()}catch{if(!$p.HasExited){exit 12}}}
   }
   foreach($p in $apps){if(!$p.HasExited -and !$p.WaitForExit(5000)){exit 12}}
   Start-Sleep -Milliseconds 100
 }
 "#;
    let status = Command::new(ps)
        .creation_flags(0x08000000)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .status()
        .ok()?
        .code()?;
    match status {
        11 | 12 => return Some(json!({"stage":"closeFailed"})),
        0 | 20 => (),
        _ => return None,
    }
    let mut bytes = 0;
    let ok = purge(&base, &mut bytes).is_ok();
    let restart_failed = status == 20
        && Command::new(updater)
            .creation_flags(0x08000000)
            .args(["--processStart", "Discord.exe"])
            .spawn()
            .is_err();
    Some(json!({"stage":if ok{"done"}else{"failed"},"bytes":bytes,"restart":restart_failed}))
}
pub fn start() -> std::thread::JoinHandle<Value> {
    std::thread::spawn(|| run().unwrap_or(json!({"stage":"failed"})))
}
#[test]
fn scoped_cache() {
    let base = env::temp_dir().join(format!("zg-fixture-{}", std::process::id()));
    fs::create_dir(&base).unwrap();
    for name in ["Cache", "Code Cache", "GPUCache", "Local Storage"] {
        let p = base.join(name).join("nested");
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join("sample"), b"abc").unwrap();
    }
    let mut n = 0;
    purge(&base, &mut n).unwrap();
    assert_eq!(n, 9);
    assert!(base.join("Local Storage/nested/sample").exists());
    purge(&base, &mut n).unwrap();
    assert_eq!(n, 9);
    fs::remove_dir_all(base).unwrap();
}
