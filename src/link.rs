//! The connection to the display. Bluetooth LE goes through the Android code (Java: `Ble.java`); TCP to the DoorMoji
//! simulator runs here, on all systems; HTTP (the browser version) in `web.rs`. All report into [`Shared`].

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use web_time::Instant;

use crate::i18n::{tr, trf};
use crate::proto::{ResultReader, Status};

/// The display answers each message. Without an answer in this time, the send failed.
pub const ANSWER_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Conn {
    #[default]
    Offline,
    Scanning,
    Connecting,
    /// The phone pairs: the display shows a code to type in.
    Pairing,
    Ready,
}

#[derive(Default)]
pub struct State {
    pub conn: Conn,
    pub peer: String,
    /// Bytes sent and total while a message goes out, and when it started.
    pub sending: Option<(usize, usize, Instant)>,
    /// The last result: success and the text for the user.
    pub message: Option<(bool, String)>,
    /// The type of the message that goes out (or went out last): the text of the result depends on it.
    pub kind: u8,
    /// A message in more than one frame (a sequence): the frames after the one that goes out, and the frame count.
    queue: VecDeque<Vec<u8>>,
    pub frames: Option<(usize, usize)>,
    /// The next frame of the queue after a RESULT OK: the interface sends it (`take_outbox`).
    outbox: Option<Vec<u8>>,
}

impl State {
    fn start(&mut self, frame: &[u8]) {
        self.sending = Some((0, frame.len(), Instant::now()));
        self.kind = frame.get(2).copied().unwrap_or(0);
        self.message = None;
    }

    pub(crate) fn stop(&mut self, ok: bool, text: String) {
        self.sending = None;
        self.queue.clear();
        self.frames = None;
        self.outbox = None;
        self.message = Some((ok, text));
    }
}

#[derive(Default)]
pub struct Shared {
    state: Mutex<State>,
    wake: Mutex<Option<Box<dyn Fn() + Send>>>,
    tcp: Mutex<Option<TcpStream>>,
    results: Mutex<ResultReader>,
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    pub fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    pub fn set_wake(&self, f: Box<dyn Fn() + Send>) {
        *lock(&self.wake) = Some(f);
    }

    pub fn update(&self, f: impl FnOnce(&mut State)) {
        f(&mut self.state());
        if let Some(w) = &*lock(&self.wake) {
            w();
        }
    }

    pub fn set_conn(&self, conn: Conn, peer: &str) {
        self.update(|s| {
            if conn != Conn::Ready && s.sending.is_some() {
                s.stop(false, tr("The connection is lost.").into());
            }
            s.conn = conn;
            s.peer = peer.into();
        });
        if conn != Conn::Ready {
            *lock(&self.results) = ResultReader::default();
        }
    }

    pub fn progress(&self, sent: usize, total: usize) {
        self.update(|s| {
            if let Some(p) = &mut s.sending {
                (p.0, p.1) = (sent, total);
            }
        });
    }

    /// Bytes from the display: results end a send.
    pub fn received(&self, data: &[u8]) {
        let results = lock(&self.results).push(data);
        for r in results {
            log::info!("display: {r:?}");
            self.update(|s| match s.queue.pop_front() {
                Some(next) if r == Status::Ok => {
                    s.start(&next);
                    if let Some((done, _)) = &mut s.frames {
                        *done += 1;
                    }
                    s.outbox = Some(next);
                }
                _ => s.stop(r == Status::Ok, r.text(s.kind)),
            });
        }
    }

    /// Marks the start of the send of one frame. False when a send is still open.
    pub fn begin_send(&self, frame: &[u8]) -> bool {
        let mut ok = false;
        self.update(|s| {
            if s.conn == Conn::Ready && s.sending.is_none() {
                s.start(frame);
                ok = true;
            }
        });
        ok
    }

    /// Marks the start of a message in more than one frame. Returns the first frame: send it as for `begin_send`.
    /// After each RESULT OK, `take_outbox` gives the next frame. The first error ends the message.
    pub fn begin_frames(&self, mut frames: Vec<Vec<u8>>) -> Option<Vec<u8>> {
        if frames.is_empty() {
            return None;
        }
        let first = frames.remove(0);
        let mut ok = false;
        self.update(|s| {
            if s.conn == Conn::Ready && s.sending.is_none() {
                s.start(&first);
                s.frames = Some((1, frames.len() + 1));
                s.queue = frames.into();
                ok = true;
            }
        });
        ok.then_some(first)
    }

    /// The next frame to send, after a RESULT OK of a message in more than one frame.
    pub fn take_outbox(&self) -> Option<Vec<u8>> {
        self.state().outbox.take()
    }

    /// Call from the interface loop: ends a send without an answer.
    pub fn check_timeout(&self) {
        let late = self
            .state()
            .sending
            .is_some_and(|(_, _, t)| t.elapsed() > ANSWER_TIMEOUT);
        if late {
            self.update(|s| s.stop(false, tr("No answer from the DoorMoji.").into()));
        }
    }

    // TCP to the simulator.

    pub fn tcp_connect(self: &Arc<Self>, addr: String) {
        self.tcp_disconnect();
        self.set_conn(Conn::Connecting, &addr);
        let me = self.clone();
        std::thread::spawn(move || {
            let stream = addr
                .to_socket_addrs()
                .ok()
                .and_then(|mut a| a.next())
                .and_then(|a| TcpStream::connect_timeout(&a, Duration::from_secs(3)).ok());
            let Some(stream) = stream else {
                me.set_conn(Conn::Offline, "");
                me.update(|s| s.message = Some((false, trf("No simulator at {}.", &[&addr]))));
                return;
            };
            let _ = stream.set_nodelay(true);
            let Ok(mut reader) = stream.try_clone() else { return };
            *lock(&me.tcp) = Some(stream);
            me.set_conn(Conn::Ready, &format!("Simulator {addr}"));
            let mut buf = [0u8; 256];
            while let Ok(n @ 1..) = reader.read(&mut buf) {
                me.received(&buf[..n]);
            }
            // Only the stream that is current goes offline: a new connection can have replaced it.
            let mut tcp = lock(&me.tcp);
            let current = tcp.as_ref().and_then(|t| t.peer_addr().ok()) == reader.peer_addr().ok();
            if current {
                *tcp = None;
                drop(tcp);
                me.set_conn(Conn::Offline, "");
            }
        });
    }

    pub fn tcp_disconnect(&self) {
        if let Some(t) = lock(&self.tcp).take() {
            let _ = t.shutdown(std::net::Shutdown::Both);
        }
    }

    pub fn tcp_send(self: &Arc<Self>, data: Vec<u8>) {
        let Some(mut stream) = lock(&self.tcp).as_ref().and_then(|t| t.try_clone().ok()) else {
            return;
        };
        let me = self.clone();
        std::thread::spawn(move || {
            for (i, chunk) in data.chunks(4096).enumerate() {
                if stream.write_all(chunk).is_err() {
                    me.update(|s| s.stop(false, tr("The connection is lost.").into()));
                    return;
                }
                me.progress((i * 4096 + chunk.len()).min(data.len()), data.len());
            }
        });
    }
}
