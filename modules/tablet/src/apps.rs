//! Apps that use the buttons of the tablet while they are in front
//! (`omniput-app` is their side).

use std::collections::BTreeMap;
use std::fs::{self, Permissions};
use std::io::{self, BufRead, BufReader, Read};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use omniput_app::protocol::{Event, Front, socket_path};
use rustix::net::{SendFlags, send};

use crate::ipc::TabletInput;

/// Longer lines are no app of ours.
const MAX_LINE: u64 = 4096;

/// The connected apps, by the number each got.
#[derive(Clone, Default)]
pub struct Apps(Arc<Mutex<BTreeMap<u64, UnixStream>>>);

impl Apps {
    fn streams(&self) -> MutexGuard<'_, BTreeMap<u64, UnixStream>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Tells an app of an event. The device loop must not wait, so one that
    /// does not read is let go.
    pub fn send(&self, app: u64, event: &Event) {
        let mut streams = self.streams();
        let Some(stream) = streams.get(&app) else {
            return;
        };
        let line = format!("{event}\n");
        let flags = SendFlags::DONTWAIT | SendFlags::NOSIGNAL;
        if send(stream, line.as_bytes(), flags) != Ok(line.len()) {
            // Its thread sees the end and reports it.
            let _ = stream.shutdown(std::net::Shutdown::Both);
            streams.remove(&app);
        }
    }
}

/// Listens for apps, and reports which is in front.
pub fn spawn_listener(tx: Sender<TabletInput>, wake: impl Fn() + Clone + Send + 'static) -> Apps {
    match socket_path() {
        Some(path) => listen(&path, tx, wake),
        None => Apps::default(),
    }
}

fn listen(path: &Path, tx: Sender<TabletInput>, wake: impl Fn() + Clone + Send + 'static) -> Apps {
    let apps = Apps::default();
    let listener = match bind(path) {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("omniput-tablet: apps cannot use the tablet's buttons: {err}");
            return apps;
        }
    };
    let accepted = apps.clone();
    std::thread::Builder::new()
        .name("tablet-apps".into())
        .spawn(move || {
            for (app, stream) in (1..).zip(listener.incoming()) {
                let Ok(stream) = stream else {
                    continue;
                };
                let Ok(writer) = stream.try_clone() else {
                    continue;
                };
                accepted.streams().insert(app, writer);
                let (apps, tx, wake) = (accepted.clone(), tx.clone(), wake.clone());
                let reader = std::thread::Builder::new().name("tablet-app".into());
                let _ = reader.spawn(move || {
                    read(app, stream, &tx, &wake);
                    apps.streams().remove(&app);
                    let _ = tx.send(TabletInput::AppGone(app));
                    wake();
                });
            }
        })
        .expect("failed to spawn tablet app listener");
    apps
}

fn bind(path: &Path) -> io::Result<UnixListener> {
    if path.exists() {
        if UnixStream::connect(path).is_ok() {
            return Err(io::Error::new(
                io::ErrorKind::AddrInUse,
                "another omniput-tablet serves them",
            ));
        }
        let _ = fs::remove_file(path);
    }
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, Permissions::from_mode(0o600))?;
    Ok(listener)
}

/// Follows what an app says until it is gone.
fn read(app: u64, stream: UnixStream, tx: &Sender<TabletInput>, wake: &impl Fn()) {
    let mut stream = BufReader::new(stream);
    let mut line = String::new();
    loop {
        line.clear();
        match stream.by_ref().take(MAX_LINE).read_line(&mut line) {
            Ok(n) if n > 0 && line.ends_with('\n') => {}
            _ => return,
        }
        if let Ok(Front(wanted)) = line.parse() {
            let _ = tx.send(TabletInput::AppFront { app, wanted });
            wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::mpsc;
    use std::time::Duration;

    use omniput_app::{Control, Wanted};

    use super::*;

    #[test]
    fn an_app_is_heard_told_and_missed() {
        let path = std::env::temp_dir().join(format!("tablet-apps-{}.sock", std::process::id()));
        let (tx, rx) = mpsc::channel();
        let next = || rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let apps = listen(&path, tx.clone(), || {});
        // A second one does not take the first one's place.
        assert!(bind(&path).is_err());
        // Only this user.
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);

        let mut app = UnixStream::connect(&path).unwrap();
        writeln!(app, "what is this\nfront pen:2").unwrap();
        // The first to come was `bind` above, which left again.
        let (id, wanted) = loop {
            if let TabletInput::AppFront { app, wanted } = next() {
                break (app, wanted);
            }
        };
        assert_eq!(wanted, Some(Wanted::Only(vec![Control::PenButton(2)])));
        let event = Event::Up {
            control: Control::PenButton(2),
        };
        apps.send(id, &event);
        let mut line = String::new();
        BufReader::new(&app).read_line(&mut line).unwrap();
        assert_eq!(line.trim().parse(), Ok(event));

        app.shutdown(std::net::Shutdown::Both).unwrap();
        while next() != TabletInput::AppGone(id) {}
        apps.send(id, &event);
        fs::remove_file(path).unwrap();
    }
}
