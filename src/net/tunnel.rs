//! Cloudflare Quick Tunnel: macht den lokalen Port des Hosts von außen erreichbar.
//!
//! Kennt Bevy nicht. Startet `cloudflared` als eigenen Kindprozess ohne Fenster und
//! beendet nur diesen, spätestens beim Verwerfen von [`Tunnel`].

use std::{
    io::{BufRead, BufReader, ErrorKind, Read},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TunnelStatus {
    #[default]
    Off,
    /// `cloudflared` ist nicht installiert
    Missing,
    Starting,
    /// Öffentliche HTTPS-Adresse
    Running(String),
    /// Ohne Adresse gescheitert, mit Ursache
    Failed(String),
    /// Lief bereits und ist von selbst zu Ende gegangen
    Ended(String),
}

/// Stand eines einzelnen Starts. Jeder Start bekommt einen eigenen, damit ein
/// auslaufender Lese-Thread nichts Neueres überschreibt.
type Shared = Arc<Mutex<TunnelStatus>>;

#[derive(Default)]
pub struct Tunnel {
    child: Option<Child>,
    status: Shared,
}

impl Tunnel {
    pub fn status(&self) -> TunnelStatus {
        self.status.lock().unwrap().clone()
    }

    pub fn address(&self) -> Option<String> {
        match self.status() {
            TunnelStatus::Running(address) => Some(address),
            _ => None,
        }
    }

    /// Kehrt sofort zurück; `status` meldet später die Adresse. Ersetzt einen
    /// laufenden Tunnel.
    pub fn start(&mut self, port: u16) {
        self.launch(&candidates(), port);
    }

    pub fn launch(&mut self, programs: &[PathBuf], port: u16) {
        self.stop();
        if !crate::test_world::tunnel_allowed() {
            *self.status.lock().unwrap() =
                TunnelStatus::Failed("Testwelten erlauben keinen öffentlichen Tunnel.".into());
            return;
        }
        for program in programs {
            let mut command = Command::new(program);
            command
                .args(["tunnel", "--no-autoupdate", "--url"])
                .arg(format!("http://127.0.0.1:{port}"))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped());
            hide_window(&mut command);
            match command.spawn() {
                Ok(mut child) => {
                    *self.status.lock().unwrap() = TunnelStatus::Starting;
                    if let Some(stderr) = child.stderr.take() {
                        let status = self.status.clone();
                        thread::spawn(move || watch(stderr, status));
                    }
                    self.child = Some(child);
                    return;
                }
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => {
                    *self.status.lock().unwrap() =
                        TunnelStatus::Failed(format!("cloudflared startet nicht: {e}"));
                    return;
                }
            }
        }
        *self.status.lock().unwrap() = TunnelStatus::Missing;
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.status = Shared::default();
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Unterdrückt das Konsolenfenster eines Hintergrundprozesses.
pub fn hide_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// Suchpfad, danach die üblichen Installationsorte: Nach einer Installation bei
/// laufendem Spiel kennt der Prozess den neuen Suchpfad noch nicht.
fn candidates() -> Vec<PathBuf> {
    let mut list = vec![PathBuf::from("cloudflared")];
    for (variable, rest) in [
        ("ProgramFiles(x86)", "cloudflared/cloudflared.exe"),
        ("ProgramFiles", "cloudflared/cloudflared.exe"),
        ("LOCALAPPDATA", "Microsoft/WinGet/Links/cloudflared.exe"),
    ] {
        if let Some(base) = std::env::var_os(variable) {
            list.push(PathBuf::from(base).join(rest));
        }
    }
    list
}

/// Liest die Ausgabe bis zum Prozessende und hält den Stand aktuell.
fn watch(stderr: impl Read, status: Shared) {
    let mut reader = BufReader::new(stderr);
    let mut line = Vec::new();
    let mut cause = String::new();
    loop {
        line.clear();
        if !matches!(reader.read_until(b'\n', &mut line), Ok(n) if n > 0) {
            break;
        }
        let text = String::from_utf8_lossy(&line);
        if let Some(address) = find_address(&text) {
            let mut status = status.lock().unwrap();
            if *status == TunnelStatus::Starting {
                *status = TunnelStatus::Running(address);
            }
        } else if let Some(error) = find_error(&text) {
            cause = error;
        }
    }
    if cause.is_empty() {
        cause = "cloudflared wurde beendet.".into();
    }
    let mut status = status.lock().unwrap();
    *status = match *status {
        TunnelStatus::Running(_) => TunnelStatus::Ended(cause),
        _ => TunnelStatus::Failed(cause),
    };
}

fn find_address(line: &str) -> Option<String> {
    line.match_indices("https://").find_map(|(start, scheme)| {
        let host: String = line[start + scheme.len()..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
            .collect();
        let name = host.strip_suffix(".trycloudflare.com")?;
        // Die Dienstadresse taucht in Fehlermeldungen auf.
        (!name.is_empty() && name != "api").then(|| format!("{scheme}{host}"))
    })
}

/// Fehlertext ohne Zeitstempel.
fn find_error(line: &str) -> Option<String> {
    let text = line.trim();
    let text = match text.split_once(" ERR ") {
        Some((_, text)) => text,
        None if text.to_ascii_lowercase().contains("failed") => text,
        None => return None,
    };
    Some(text.trim().chars().take(240).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn findet_nur_die_eigene_adresse() {
        assert_eq!(
            find_address("INF |  https://a-b-1.trycloudflare.com    |").as_deref(),
            Some("https://a-b-1.trycloudflare.com")
        );
        for line in [
            r#"failed to request quick Tunnel: Post "https://api.trycloudflare.com/tunnel": EOF"#,
            "https://developers.cloudflare.com/x",
            "https://trycloudflare.com",
        ] {
            assert_eq!(find_address(line), None);
        }
    }

    #[test]
    fn meldet_ende_und_ursache() {
        let run = |text: &str| {
            let status = Arc::new(Mutex::new(TunnelStatus::Starting));
            watch(text.as_bytes(), status.clone());
            status.lock().unwrap().clone()
        };
        assert_eq!(
            run("2026 INF los\n2026 ERR kein Netz\n"),
            TunnelStatus::Failed("kein Netz".into())
        );
        assert!(matches!(
            run("https://a.trycloudflare.com\n"),
            TunnelStatus::Ended(_)
        ));
    }

    #[test]
    fn fehlendes_programm() {
        let mut tunnel = Tunnel::default();
        tunnel.launch(&["gibt-es-nicht-xyz".into()], 1);
        assert_eq!(tunnel.status(), TunnelStatus::Missing);
    }
}
