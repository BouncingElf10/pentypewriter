use std::fmt;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::time::Duration;

use serialport::{ClearBuffer, SerialPort, SerialPortType};
use crate::debug_log;

const EBB_VID: u16 = 0x04D8;
const EBB_PID: u16 = 0xFD92;
const TIMEOUT: Duration = Duration::from_secs(2);
const RESYNC_WAIT: Duration = Duration::from_millis(1200);

#[derive(Debug)]
pub enum PlotterError {
    NotFound,
    Serial(serialport::Error),
    Io(io::Error),
    Device(String),
    NoReply(String),
}

impl fmt::Display for PlotterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(f, "no EBB board found; is the USB cable plugged in?"),
            Self::Serial(e) => write!(f, "serial error: {e}"),
            Self::Io(e) => write!(f, "io error: {e}"),
            Self::Device(m) => write!(f, "board error: {m}"),
            Self::NoReply(c) => write!(f, "no reply to `{c}`"),
        }
    }
}

impl std::error::Error for PlotterError {}

impl From<serialport::Error> for PlotterError {
    fn from(e: serialport::Error) -> Self {
        Self::Serial(e)
    }
}

impl From<io::Error> for PlotterError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, PlotterError>;
pub fn find_ports() -> Result<Vec<String>> {
    Ok(serialport::available_ports()?
        .into_iter()
        .filter(|p| matches!(&p.port_type,
            SerialPortType::UsbPort(u) if u.vid == EBB_VID && u.pid == EBB_PID))
        .map(|p| p.port_name)
        .collect())
}

pub struct PenConnection<T: Read + Write = Box<dyn SerialPort>> {
    link: BufReader<T>,
}

impl PenConnection {
    pub fn connect() -> Result<Self> {
        debug_log::log("searching for EBB board");
        let name = find_ports()?.into_iter().next().ok_or(PlotterError::NotFound)?;
        Self::open(&name)
    }

    pub fn open(port: &str) -> Result<Self> {
        debug_log::log(format!("opening port {port}"));
        let mut port = serialport::new(port, 9600).timeout(TIMEOUT).open()?;
        debug_log::log("port opened");
        resync(port.as_mut())?;
        Ok(Self::from_stream(port))
    }
}

fn resync(port: &mut dyn SerialPort) -> Result<()> {
    port.write_all(b"\r")?;
    port.flush()?;
    std::thread::sleep(RESYNC_WAIT);
    port.clear(ClearBuffer::Input)?;
    debug_log::log("port resynced");
    Ok(())
}

impl<T: Read + Write> PenConnection<T> {
    pub fn from_stream(stream: T) -> Self {
        Self { link: BufReader::new(stream) }
    }

    pub fn send(&mut self, cmd: &str) -> Result<Vec<String>> {
        debug_log::log(cmd);
        let result = self.send_inner(cmd);
        match &result {
            Ok(data) if data.is_empty() => debug_log::log("OK"),
            Ok(data) => debug_log::log(format!("OK {data:?}")),
            Err(e) => debug_log::log(format!("`{cmd}` failed: {e}")),
        }
        result
    }

    fn send_inner(&mut self, cmd: &str) -> Result<Vec<String>> {
        let out = self.link.get_mut();
        out.write_all(cmd.as_bytes())?;
        out.write_all(b"\r")?;
        out.flush()?;

        let mut data = Vec::new();
        loop {
            let mut line = String::new();
            if self.link.read_line(&mut line)? == 0 {
                return Err(PlotterError::NoReply(cmd.to_string()));
            }
            let line = line.trim();
            if line == "OK" {
                return Ok(data);
            } else if let Some(msg) = line.strip_prefix('!') {
                return Err(PlotterError::Device(msg.trim().to_string()));
            } else if !line.is_empty() {
                data.push(line.to_string());
            }
        }
    }

    pub fn version(&mut self) -> Result<String> {
        debug_log::log("V");
        let result = self.version_inner();
        match &result {
            Ok(v) => debug_log::log(v),
            Err(e) => debug_log::log(format!("`V` failed: {e}")),
        }
        result
    }

    fn version_inner(&mut self) -> Result<String> {
        let out = self.link.get_mut();
        out.write_all(b"V\r")?;
        out.flush()?;
        let mut line = String::new();
        if self.link.read_line(&mut line)? == 0 {
            return Err(PlotterError::NoReply("V".into()));
        }
        Ok(line.trim().to_string())
    }
}