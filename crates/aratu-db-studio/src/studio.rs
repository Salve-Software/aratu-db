//! The port of the Studio, and who may use it.

use std::io::{self, ErrorKind};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::thread;
use std::time::Duration;

use crate::relay::Relay;
use crate::request::Asked;
use crate::{page, socket};

/// Where each app looks for the Studio.
pub const PORT: u16 = 7377;

const PATIENCE: Duration = Duration::from_secs(5);
const SOON: Duration = Duration::from_millis(200);
const SOMEWHERE: (Ipv4Addr, u16) = (Ipv4Addr::new(192, 0, 2, 1), 9);

/// The apps that can connect. The page opens on this computer alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    ThisComputer,
    Network,
}

/// The program between the page and the apps.
pub struct Studio {
    listeners: Vec<TcpListener>,
    relay: Relay,
    address: Option<IpAddr>,
}

impl Studio {
    /// Takes a port of this computer, or a free one for `0`.
    pub fn open(port: u16, reach: Reach) -> io::Result<Self> {
        let is_taken = port != 0 && is_answered(port);
        let (host, address) = match reach {
            Reach::ThisComputer => (Ipv4Addr::LOCALHOST, None),
            Reach::Network => (Ipv4Addr::UNSPECIFIED, address_in_the_network()),
        };
        let listener = match TcpListener::bind((host, port)) {
            Ok(listener) if !is_taken => listener,
            Err(error) if error.kind() != ErrorKind::AddrInUse => return Err(error),
            _ => {
                let told = format!("port {port} is in use, maybe by a Studio that is open already");
                return Err(io::Error::new(ErrorKind::AddrInUse, told));
            }
        };
        let port = listener.local_addr()?.port();
        let mut listeners = vec![listener];
        listeners.extend(TcpListener::bind((Ipv6Addr::LOCALHOST, port)));
        Ok(Self {
            listeners,
            relay: Relay::new(address),
            address,
        })
    }

    /// The port that it has.
    pub fn port(&self) -> io::Result<u16> {
        Ok(self.listeners[0].local_addr()?.port())
    }

    /// What a phone calls this computer, if apps of the network can connect.
    pub fn address(&self) -> Option<IpAddr> {
        self.address
    }

    /// Answers the page and the apps, until the program ends.
    pub fn serve(&self) {
        thread::scope(|threads| {
            for listener in &self.listeners {
                threads.spawn(move || {
                    for stream in listener.incoming() {
                        match stream {
                            Ok(stream) => drop(threads.spawn(|| self.answer(stream))),
                            Err(_) => thread::sleep(SOON),
                        }
                    }
                });
            }
        });
    }

    fn answer(&self, stream: TcpStream) {
        let from = stream.peer_addr().map(|from| from.ip());
        let is_of_this_computer = from.is_ok_and(|from| from.is_loopback());
        let is_patient = stream.set_read_timeout(Some(PATIENCE)).is_ok()
            && stream.set_write_timeout(Some(PATIENCE)).is_ok();
        let Some(asked) = Asked::read(&stream).filter(|_| is_patient) else {
            return;
        };
        if asked.is_of_another_page() {
            page::refuse(&stream);
        } else if asked.wants_a_socket() {
            if let Some(incoming) = socket::open(stream, asked) {
                self.relay.follow(incoming, is_of_this_computer);
            }
        } else if is_of_this_computer {
            page::send(&stream, asked.request.uri().path());
        } else {
            page::refuse(&stream);
        }
    }
}

// A Mac gives the port of one address to a program, also if another one has that port of all addresses.
fn is_answered(port: u16) -> bool {
    let here = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    TcpStream::connect_timeout(&here, SOON).is_ok()
}

// Nothing is sent: the system only says which of its addresses it would send from.
fn address_in_the_network() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect(SOMEWHERE).ok()?;
    let address = socket.local_addr().ok()?.ip();
    (!address.is_loopback() && !address.is_unspecified()).then_some(address)
}
