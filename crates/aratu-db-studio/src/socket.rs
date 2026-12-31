//! A socket that one thread reads. What is sent waits in a line for another one, so that nobody waits for who reads slowly.

use std::io::{self, ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use tungstenite::handshake::server::{create_response, write_response};
use tungstenite::protocol::Role;
use tungstenite::{Bytes, Error, Message, Utf8Bytes, WebSocket};

use crate::request::Asked;

const PATIENCE: Duration = Duration::from_secs(20);

// The thread that reads answers a ping, while the other one sends. A frame has a turn of its own, or two would mix.
#[derive(Clone)]
struct Wire {
    stream: Arc<TcpStream>,
    turn: Arc<Mutex<()>>,
}

pub(crate) struct Incoming {
    socket: WebSocket<Wire>,
    outgoing: Outgoing,
}

#[derive(Clone)]
pub(crate) struct Outgoing {
    line: Sender<Message>,
    stream: Arc<TcpStream>,
}

pub(crate) fn open(stream: TcpStream, asked: Asked) -> Option<Incoming> {
    let response = create_response(&asked.request).ok()?;
    write_response(&stream, &response).ok()?;
    joined(stream, asked.rest, PATIENCE).ok()
}

pub(crate) fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Read for Wire {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        self.stream.as_ref().read(into)
    }
}

impl Write for Wire {
    fn write(&mut self, frames: &[u8]) -> io::Result<usize> {
        let _turn = locked(&self.turn);
        self.stream.as_ref().write_all(frames)?;
        Ok(frames.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Incoming {
    pub(crate) fn outgoing(&self) -> Outgoing {
        self.outgoing.clone()
    }

    // A phone that lost its network says nothing. It is asked whether it is still there, and has as long again to answer.
    pub(crate) fn next(&mut self) -> Option<Utf8Bytes> {
        let mut is_asked = false;
        loop {
            match self.socket.read() {
                Ok(Message::Text(text)) => return Some(text),
                Ok(_) => is_asked = false,
                Err(Error::Io(error)) if is_late(&error) && !is_asked => {
                    self.outgoing.put(Message::Ping(Bytes::new()));
                    is_asked = true;
                }
                Err(_) => return None,
            }
        }
    }
}

impl Drop for Incoming {
    fn drop(&mut self) {
        self.outgoing.close();
    }
}

impl Outgoing {
    pub(crate) fn send(&self, text: impl Into<Utf8Bytes>) {
        self.put(Message::Text(text.into()));
    }

    pub(crate) fn close(&self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }

    fn put(&self, message: Message) {
        let _ = self.line.send(message);
    }
}

fn joined(stream: TcpStream, rest: Vec<u8>, patience: Duration) -> io::Result<Incoming> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(patience))?;
    let stream = Arc::new(stream);
    let wire = Wire {
        stream: Arc::clone(&stream),
        turn: Arc::default(),
    };
    let (line, waiting) = mpsc::channel();
    let sends = wire.clone();
    thread::Builder::new().spawn(move || send_all(sends, waiting))?;
    Ok(Incoming {
        socket: WebSocket::from_partially_read(wire, rest, Role::Server, None),
        outgoing: Outgoing { line, stream },
    })
}

fn send_all(wire: Wire, waiting: Receiver<Message>) {
    let stream = Arc::clone(&wire.stream);
    let mut socket = WebSocket::from_raw_socket(wire, Role::Server, None);
    let _ = waiting
        .into_iter()
        .try_for_each(|message| socket.send(message));
    let _ = stream.shutdown(Shutdown::Both);
}

fn is_late(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    const SHORT: Duration = Duration::from_millis(50);

    fn pair() -> (Incoming, WebSocket<TcpStream>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
        let address = listener.local_addr().expect("an address");
        let phone = TcpStream::connect(address).expect("a connection");
        let (stream, _) = listener.accept().expect("a phone");
        let incoming = joined(stream, Vec::new(), SHORT).expect("a socket");
        (
            incoming,
            WebSocket::from_raw_socket(phone, Role::Client, None),
        )
    }

    #[test]
    fn a_phone_that_does_not_answer_is_left() {
        let (mut incoming, _silent) = pair();
        assert_eq!(incoming.next(), None);
    }

    #[test]
    fn a_phone_that_only_listens_stays() {
        let (mut incoming, mut phone) = pair();
        let listening = thread::spawn(move || {
            for _ in 0..4 {
                assert_eq!(phone.read().expect("a ping"), Message::Ping(Bytes::new()));
                phone.flush().expect("the answer to it");
            }
            phone.send(Message::text("late")).expect("a connection");
            phone
        });
        assert_eq!(incoming.next().as_deref(), Some("late"));
        listening.join().expect("a phone");
    }

    #[test]
    fn frames_of_several_threads_do_not_mix() {
        let (mut incoming, mut phone) = pair();
        let outgoing = incoming.outgoing();
        let long = "x".repeat(1_000_000);
        thread::scope(|threads| {
            for _ in 0..4 {
                threads.spawn(|| (0..8).for_each(|_| outgoing.send(long.as_str())));
            }
            threads.spawn(|| incoming.next());
            let mut heard = 0;
            while heard < 32 {
                phone.write(Message::Ping(Bytes::new())).expect("a ping");
                if let Message::Text(text) = phone.read().expect("a whole frame") {
                    assert!(text == long.as_str());
                    heard += 1;
                }
            }
            drop(phone);
        });
    }
}
