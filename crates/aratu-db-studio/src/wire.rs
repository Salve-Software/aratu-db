//! A stream that two threads write to. A frame has a turn of its own, or two of them would mix.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};

use crate::socket::locked;

#[derive(Clone)]
pub(crate) struct Wire {
    pub(crate) stream: Arc<TcpStream>,
    turn: Arc<Mutex<()>>,
}

impl Wire {
    pub(crate) fn new(stream: TcpStream) -> Self {
        Self {
            stream: Arc::new(stream),
            turn: Arc::default(),
        }
    }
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
