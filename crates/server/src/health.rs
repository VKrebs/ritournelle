//! The `health` command, for a container or a service manager to ask.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::time::Duration;

use anyhow::{Context, Result, ensure};

/// How long to wait to connect, to send and to receive.
const LIMIT: Duration = Duration::from_secs(3);

/// Succeeds when the server that listens on this address says it is well.
pub fn check(listen: SocketAddr) -> Result<()> {
    let address = reachable(listen);
    let status = status_line(address).with_context(|| {
        format!(
            "No server answers at {address}. Check that `ritournelle serve` runs and that \
             --listen or RITOURNELLE_LISTEN is the same for both."
        )
    })?;
    ensure!(
        status.starts_with("HTTP/1.1 200 "),
        "The server at {address} is not healthy: it answered \"{}\". Look at its log.",
        status.trim_end()
    );
    Ok(())
}

/// A server that listens on every address is asked on this machine's own.
fn reachable(mut address: SocketAddr) -> SocketAddr {
    if address.ip().is_unspecified() {
        address.set_ip(match address {
            SocketAddr::V4(_) => Ipv4Addr::LOCALHOST.into(),
            SocketAddr::V6(_) => Ipv6Addr::LOCALHOST.into(),
        });
    }
    address
}

/// Plain HTTP by hand, which spares a client library for one request.
fn status_line(address: SocketAddr) -> io::Result<String> {
    let mut stream = TcpStream::connect_timeout(&address, LIMIT)?;
    stream.set_read_timeout(Some(LIMIT))?;
    stream.set_write_timeout(Some(LIMIT))?;
    stream
        .write_all(b"GET /api/health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
    let mut line = String::new();
    // Bounded, in case something else listens there and never ends the line.
    BufReader::new(stream.take(1024)).read_line(&mut line)?;
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_on_every_address_is_asked_on_the_loopback_one() {
        for (listen, asked) in [
            ("0.0.0.0:80", "127.0.0.1:80"),
            ("[::]:80", "[::1]:80"),
            ("192.0.2.1:80", "192.0.2.1:80"),
        ] {
            let listen: SocketAddr = listen.parse().unwrap();
            assert_eq!(reachable(listen).to_string(), asked);
        }
    }
}
