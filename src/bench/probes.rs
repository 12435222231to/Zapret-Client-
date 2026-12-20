use super::*;
use std::{
    os::windows::process::CommandExt,
    process::{Command, Output, Stdio},
};

const DEFAULTS: &str = r#"
DiscordMain="https://discord.com"
DiscordGateway="https://gateway.discord.gg"
DiscordCDN="https://cdn.discordapp.com"
DiscordUpdates="https://updates.discord.com"
YouTubeWeb="https://www.youtube.com"
YouTubeShort="https://youtu.be"
YouTubeImage="https://i.ytimg.com"
YouTubeVideoRedirect="https://redirector.googlevideo.com"
GoogleMain="https://www.google.com"
GoogleGstatic="https://www.gstatic.com"
CloudflareWeb="https://www.cloudflare.com"
CloudflareCDN="https://cdnjs.cloudflare.com"
CloudflareDNS1111="PING:1.1.1.1"
CloudflareDNS1001="PING:1.0.0.1"
GoogleDNS8888="PING:8.8.8.8"
GoogleDNS8844="PING:8.8.4.4"
Quad9DNS="PING:9.9.9.9"
"#;
#[derive(Debug)]
pub struct Target {
    name: String,
    host: String,
    url: Option<String>,
}
fn parse(s: &str) -> Vec<Target> {
    let mut list = Vec::<Target>::new();
    for line in s.trim_start_matches('\u{feff}').lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let name = key.trim();
        let Some(value) = value
            .trim()
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
        else {
            continue;
        };
        if name.is_empty()
            || !name.chars().all(|c| c.is_alphanumeric() || c == '_')
            || value.contains(['\r', '\n', '"', ' '])
        {
            continue;
        }
        let (host, url) = if let Some(ip) = value.strip_prefix("PING:") {
            (ip, None)
        } else {
            let Some(net) = value
                .strip_prefix("https://")
                .or_else(|| value.strip_prefix("http://"))
            else {
                continue;
            };
            (
                net.split(['/', ':', '?', '#']).next().unwrap_or(""),
                Some(value.to_string()),
            )
        };
        if host.is_empty()
            || host.starts_with('-')
            || !host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))
        {
            continue;
        }
        list.retain(|t| t.name != name);
        list.push(Target {
            name: name.into(),
            host: host.into(),
            url,
        })
    }
    list
}
pub fn targets(folder: &Path) -> Result<Vec<Target>, String> {
    let path = folder.join(r"utils\targets.txt");
    let list = if !path.exists() {
        parse(DEFAULTS)
    } else {
        parse(&fs::read_to_string(path).map_err(err)?)
    };
    if list.iter().all(|t| t.url.is_none()) {
        return Err("Нет адресов HTTP в utils\\targets.txt.".into());
    }
    for exe in ["ping.exe", "curl.exe"] {
        if !system_exe(exe).is_file() {
            return Err(format!("В Windows не найден {exe}."));
        }
    }
    Ok(list)
}

fn run(mut cmd: Command, stop: &AtomicBool) -> Option<Output> {
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    let mut child = cmd
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let t = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return child.wait_with_output().ok(),
            Ok(None) if !stop.load(Ordering::Relaxed) && t.elapsed() < Duration::from_secs(6) => {
                thread::sleep(Duration::from_millis(40))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[derive(Default, Debug)]
struct Sample {
    ok: u32,
    errors: u32,
    unsupported: u32,
    ping: bool,
    ms: Vec<u32>,
    image: Option<u32>,
}

fn request(url: &str, args: &[&str], image: bool, stop: &AtomicBool) -> Result<u32, bool> {
    let mut cmd = Command::new(system_exe("curl.exe"));
    cmd.args([
        "-q",
        "--noproxy",
        "*",
        "-g",
        "-sS",
        "-m",
        "4",
        "--connect-timeout",
        "2",
        "-o",
        "NUL",
        "-w",
        "%{http_code} %{time_total} %{size_download} %{content_type}",
    ]);
    if image {
        cmd.args(["--max-filesize", "262144"]);
    } else {
        cmd.arg("-I");
    }
    cmd.args(args).args(["--url", url]);
    let out = run(cmd, stop).ok_or(false)?;
    if !out.status.success() {
        let e = String::from_utf8_lossy(&out.stderr).to_ascii_lowercase();
        return Err(out.status.code() == Some(35)
            || [
                "unsupported protocol",
                "not supported",
                "does not support",
                "unknown option",
                "unsupported option",
                "unsupported feature",
            ]
            .iter()
            .any(|k| e.contains(k)));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut info = text.split_whitespace();
    let code = info.next().unwrap_or("000");
    let ms = info
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .ok_or(false)?
        * 1000.;
    // Standard HEAD tests measure connectivity. Only a complete 2xx image
    // response can be used to describe actual image loading.
    if code == "000"
        || image
            && (!code.starts_with('2')
                || info.next().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) < 100
                || !info.next().unwrap_or("").starts_with("image/"))
    {
        return Err(false);
    }
    Ok(ms.round() as u32)
}
fn measure(t: &Target, stop: &AtomicBool) -> Sample {
    let mut s = Sample::default();
    if let Some(url) = &t.url {
        for flags in [
            &["--http1.1"][..],
            &["--tlsv1.2", "--tls-max", "1.2"],
            &["--tlsv1.3", "--tls-max", "1.3"],
        ] {
            match request(url, flags, false, stop) {
                Ok(ms) => {
                    s.ok += 1;
                    s.ms.push(ms)
                }
                Err(true) => s.unsupported += 1,
                Err(false) => s.errors += 1,
            }
        }
        let picture = match t.host.as_str() {
            "i.ytimg.com" => Some("https://i.ytimg.com/vi/aqz-KE-bpKQ/default.jpg"),
            "cdn.discordapp.com" => Some("https://cdn.discordapp.com/embed/avatars/0.png"),
            _ => None,
        };
        if let Some(url) = picture {
            s.image = Some(request(url, &[], true, stop).unwrap_or(u32::MAX))
        }
    }
    let mut ping = Command::new(system_exe("ping.exe"));
    ping.args(["-4", "-n", "1", "-w", "1000", &t.host]);
    s.ping = run(ping, stop).is_some_and(|o| {
        o.status.success()
            && String::from_utf8_lossy(&o.stdout)
                .to_ascii_lowercase()
                .contains("ttl=")
    });
    s
}
pub fn check(list: &[Target], stop: &AtomicBool, mut progress: impl FnMut(usize)) -> Value {
    let (send, recv) = mpsc::channel();
    let mut samples = Vec::new();
    thread::scope(|scope| {
        let workers = list.len().min(16);
        for i in 0..workers {
            let tx = send.clone();
            scope.spawn(move || {
                for idx in (i..list.len()).step_by(workers) {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let _ = tx.send((idx, measure(&list[idx], stop)));
                }
            });
        }
        drop(send);
        for sample in recv {
            samples.push(sample);
            progress(samples.len())
        }
    });
    samples.sort_by_key(|s| s.0);
    summarize(list, samples)
}
fn summarize(list: &[Target], samples: Vec<(usize, Sample)>) -> Value {
    let (mut ok, mut errors, mut unsupported, mut ping, mut images, mut slow) = (0, 0, 0, 0, 0, 0);
    let mut delays = Vec::new();
    let mut notes = Vec::new();
    let mut unavailable = Vec::new();
    for (i, s) in samples {
        ok += s.ok;
        errors += s.errors;
        unsupported += s.unsupported;
        ping += u32::from(s.ping);
        delays.extend(s.ms);
        let t = &list[i];
        let image = match t.host.as_str() {
            "i.ytimg.com" => "Превью YouTube",
            _ => "Аватар Discord",
        };
        match s.image {
            Some(u32::MAX) => notes.push(format!(
                "Не удалось загрузить {}",
                if t.host == "i.ytimg.com" {
                    "превью YouTube"
                } else {
                    "аватар Discord"
                }
            )),
            Some(ms) => {
                images += 1;
                if ms >= 1500 {
                    slow += 1;
                    notes.push(format!(
                        "{image} загружается долго ({} с)",
                        format!("{:.1}", ms as f32 / 1000.).replace(".", ",")
                    ))
                }
            }
            _ => {}
        }
        if s.errors > 0 && s.ok == 0 && s.image.is_none() {
            unavailable.push(
                match t.host.as_str() {
                    "discord.com" => "Discord",
                    "gateway.discord.gg" => "шлюз Discord",
                    "updates.discord.com" => "обновления Discord",
                    "www.youtube.com" => "YouTube",
                    "youtu.be" => "ссылки YouTube",
                    "redirector.googlevideo.com" => "сервер видео YouTube",
                    "www.google.com" => "Google",
                    "www.gstatic.com" => "ресурсы Google",
                    "www.cloudflare.com" => "Cloudflare",
                    "cdnjs.cloudflare.com" => "CDN Cloudflare",
                    _ => &t.name,
                }
                .to_owned(),
            );
        }
    }
    delays.sort_unstable();
    let ms = delays.get(delays.len() / 2).copied();
    if !unavailable.is_empty() {
        notes.push(format!("Нет ответа от {}", unavailable.join(", ")))
    }
    if ms.is_some_and(|v| v >= 1500) {
        notes.push("Медленный отклик сайтов".into())
    }
    if ping == 0 && ok > 0 {
        notes.push("Нет ответов на пинг".into())
    }
    let total = ok + errors;
    let (grade, tone) = if total == 0 {
        ("Нет данных", "neutral")
    } else if ok == 0 {
        ("Очень плохо", "bad")
    } else if ok * 2 < total {
        ("Плохо", "bad")
    } else if errors > 0 || !notes.is_empty() {
        ("Есть проблемы", "warn")
    } else {
        ("Отлично", "good")
    };
    if total == 0 {
        notes.push("Протоколы не поддерживаются".into())
    } else if ok == 0 && total > 0 {
        notes = vec!["Ни один HTTP-запрос не прошёл".into()]
    } else if notes.is_empty() && errors > 0 {
        notes.push(format!("Ошибок HTTP и TLS — {errors}"))
    } else if notes.is_empty() && total > 0 {
        notes.push("Все доступные проверки HTTP и TLS пройдены".into())
    }
    json!({"ok":ok,"total":total,"unsupported":unsupported,"ping":ping,"targets":list.len(),"ms":ms,"images":images,"slow":slow,"grade":grade,"tone":tone,"note":notes.join(". ")})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn targets_and_images() {
        let list=parse("# example\nYouTubeImage = \"https://i.ytimg.com\"\nPing = \"PING:1.1.1.1\"\nother=\"file:///local\"");
        assert_eq!(list.len(), 2);
        let r = summarize(
            &list,
            vec![(
                0,
                Sample {
                    ok: 2,
                    unsupported: 1,
                    image: Some(1800),
                    ..Default::default()
                },
            )],
        );
        assert_eq!(r["total"], 2);
        assert!(r["note"].as_str().unwrap().contains("долго"));
        let r = summarize(
            &list,
            vec![(
                0,
                Sample {
                    errors: 3,
                    ..Default::default()
                },
            )],
        );
        assert_eq!(r["grade"], "Очень плохо");
        assert_eq!(parse(DEFAULTS).len(), 17);
    }
}

#[test]
fn loopback_standard_probes() {
    use std::io::{Read, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", server.local_addr().unwrap());
    let responder = thread::spawn(move || {
        for stream in server.incoming().take(3) {
            let mut socket = stream.unwrap();
            socket.read(&mut [0u8; 2048]).unwrap();
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .unwrap();
        }
    });
    let list = parse(&format!("Local = \"{url}\""));
    let result = check(&list, &AtomicBool::new(false), |_| {});
    assert_eq!(result["ok"], 3);
    assert_eq!(result["ping"], 1);
    responder.join().unwrap();
}
