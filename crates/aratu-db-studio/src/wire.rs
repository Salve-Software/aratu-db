//! A stream that two threads write to. A frame has a turn of its own, or two of them would mix.

use std::io::{self, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::socket::locked;

const A_MOMENT: Duration = Duration::from_millis(5);
// What a system says that has no memory for the network. It has some again a moment later.
const NO_BUFFERS: i32 = if cfg!(target_os = "windows") {
    10055
} else if cfg!(target_os = "linux") {
    105
} else {
    55
};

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
        write_whole(self.stream.as_ref(), frames)?;
        Ok(frames.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn write_whole(mut stream: impl Write, mut frames: &[u8]) -> io::Result<()> {
    while !frames.is_empty() {
        match stream.write(frames) {
            Ok(0) => return Err(ErrorKind::WriteZero.into()),
            Ok(count) => frames = &frames[count..],
            Err(error) if error.raw_os_error() == Some(NO_BUFFERS) => thread::sleep(A_MOMENT),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Busy {
        answers: Vec<io::Result<usize>>,
        written: Vec<u8>,
    }

    impl Write for Busy {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let count = self.answers.pop().unwrap_or(Ok(bytes.len()))?;
            self.written.extend_from_slice(&bytes[..count]);
            Ok(count)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_frame_is_whole_although_the_system_had_no_memory_for_it() {
        let full = || Err(io::Error::from_raw_os_error(NO_BUFFERS));
        let mut stream = Busy {
            answers: vec![Ok(3), full(), full(), Ok(2), full()],
            written: Vec::new(),
        };
        write_whole(&mut stream, b"a whole frame").expect("a busy system");
        assert_eq!(stream.written, b"a whole frame");
    }

    #[test]
    fn a_connection_that_is_gone_is_an_error() {
        let mut stream = Busy {
            answers: vec![Err(ErrorKind::BrokenPipe.into()), Ok(2)],
            written: Vec::new(),
        };
        let gone = write_whole(&mut stream, b"a whole frame").expect_err("nobody there");
        assert_eq!(gone.kind(), ErrorKind::BrokenPipe);
    }
}
