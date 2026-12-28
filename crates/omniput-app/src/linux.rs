//! The link over the Unix socket of `omniput-tablet`.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::protocol::{Control, Event, Front, Wanted};

/// How often omniput is looked for while it does not run.
const RETRY: Duration = Duration::from_secs(2);
/// omniput reads at once. When it does not, it hangs, and the app must not.
const WRITE_TIMEOUT: Duration = Duration::from_millis(50);

#[derive(Default)]
struct Shared {
    front: Option<Front>,
    stream: Option<UnixStream>,
    events: Vec<Event>,
}

impl Shared {
    fn send(&mut self) {
        let Some(front) = &self.front else {
            return;
        };
        if let Some(stream) = &mut self.stream
            && writeln!(stream, "{front}").is_err()
        {
            // The reader sees the end and begins anew.
            let _ = stream.shutdown(std::net::Shutdown::Both);
            self.stream = None;
        }
    }
}

pub struct Link {
    shared: Arc<Mutex<Shared>>,
    /// Ends the thread when it is dropped.
    _alive: Sender<()>,
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Link {
    pub fn new(path: Option<PathBuf>, wake: Box<dyn Fn() + Send>) -> Self {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (alive, ended) = mpsc::channel();
        if let Some(path) = path {
            let shared = shared.clone();
            // An app without this thread is one without omniput.
            let _ = std::thread::Builder::new()
                .name("omniput-app".into())
                .spawn(move || run(&path, &shared, &ended, &wake));
        }
        Self {
            shared,
            _alive: alive,
        }
    }

    pub fn set_front(&self, wanted: Option<Wanted>) {
        let mut shared = lock(&self.shared);
        let front = Some(Front(wanted));
        if shared.front != front {
            shared.front = front;
            shared.send();
        }
    }

    pub fn events(&self) -> Vec<Event> {
        std::mem::take(&mut lock(&self.shared).events)
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        // Ends the reading, and with it the thread.
        if let Some(stream) = lock(&self.shared).stream.take() {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
    }
}

fn run(path: &std::path::Path, shared: &Mutex<Shared>, ended: &Receiver<()>, wake: &dyn Fn()) {
    loop {
        if let Ok(stream) = UnixStream::connect(path) {
            read(stream, shared, wake);
        }
        if ended.recv_timeout(RETRY) != Err(RecvTimeoutError::Timeout) {
            return;
        }
    }
}

/// Takes events until the connection ends.
fn read(stream: UnixStream, shared: &Mutex<Shared>, wake: &dyn Fn()) {
    let Ok(writer) = stream.try_clone() else {
        return;
    };
    let _ = writer.set_write_timeout(Some(WRITE_TIMEOUT));
    {
        let mut shared = lock(shared);
        shared.stream = Some(writer);
        shared.send();
    }
    let mut held: Vec<Control> = Vec::new();
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { break };
        let Ok(event) = line.parse::<Event>() else {
            continue;
        };
        match event {
            Event::Down { control, .. } if !held.contains(&control) => held.push(control),
            Event::Up { control } if held.contains(&control) => held.retain(|c| *c != control),
            Event::Turn { .. } => {}
            Event::Down { .. } | Event::Up { .. } => continue,
        }
        lock(shared).events.push(event);
        wake();
    }
    let mut shared = lock(shared);
    shared.stream = None;
    if !held.is_empty() {
        shared
            .events
            .extend(held.into_iter().map(|control| Event::Up { control }));
        drop(shared);
        wake();
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixListener;

    use super::*;

    #[test]
    fn an_app_says_what_it_uses_and_gets_it_released_when_omniput_ends() {
        let path = std::env::temp_dir().join(format!("omniput-app-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let (woken, wakes) = mpsc::channel();
        let link = Link::new(
            Some(path.clone()),
            Box::new(move || woken.send(()).unwrap()),
        );
        let control = Control::PenButton(2);
        let wanted = Some(Wanted::Only(vec![control]));
        link.set_front(wanted.clone());
        link.set_front(wanted);

        let (stream, _) = listener.accept().unwrap();
        let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
        assert_eq!(lines.next().unwrap().unwrap(), "front pen:2");
        // The same again was not sent, so this is next.
        link.set_front(None);
        loop {
            // It may be told once more when the connection came about in between.
            match lines.next().unwrap().unwrap().as_str() {
                "back" => break,
                line => assert_eq!(line, "front pen:2"),
            }
        }

        let mut writer = &stream;
        writeln!(writer, "down pen:2 a1\nsomething new\nup pen:3").unwrap();
        wakes.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(
            link.events(),
            [Event::Down {
                control,
                pen: Some(0xa1)
            }]
        );
        drop(lines);
        drop(stream);
        wakes.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(link.events(), [Event::Up { control }]);

        // omniput comes back: it is told again.
        let (stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        assert_eq!(line, "back\n");
        std::fs::remove_file(path).unwrap();
    }
}
