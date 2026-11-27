use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};

pub const EMULATOR_PORT: u16 = 3615;

pub struct TcpTransport {
    listener: TcpListener,
    client: Option<TcpStream>,
}

impl TcpTransport {
    pub fn bind() -> io::Result<Self> {
        Self::bind_to(EMULATOR_PORT)
    }

    pub fn bind_to(port: u16) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        listener.set_nonblocking(true)?;

        Ok(Self {
            listener,
            client: None,
        })
    }

    /// Whether a server is on the other end. Without one the Minitel is in
    /// its local state, where the modem is looped back on itself.
    pub fn is_connected(&self) -> bool {
        self.client.is_some()
    }

    pub fn read_available(&mut self) -> io::Result<Option<Vec<u8>>> {
        if self.client.is_none() {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(true)?;
                    self.client = Some(stream);
                }
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => return Ok(None),
                Err(err) => return Err(err),
            }
        }

        if let Some(client) = self.client.as_mut() {
            let mut buffer = [0u8; 1024];
            match client.read(&mut buffer) {
                Ok(0) => {
                    self.client = None;
                    Ok(None)
                }
                Ok(n) => Ok(Some(buffer[..n].to_vec())),
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => Ok(None),
                Err(err) => {
                    self.client = None;
                    Err(err)
                }
            }
        } else {
            Ok(None)
        }
    }

    pub fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        if let Some(client) = self.client.as_mut() {
            client.write_all(bytes)?;
            client.flush()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bind_and_connect() {
        //port 0 lets the system pick a free one, the fixed port may well be
        //taken by a running emulator
        let transport = TcpTransport::bind_to(0);
        assert!(transport.is_ok());
    }
}
