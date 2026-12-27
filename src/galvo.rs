//! Sending a job to a galvo laser's JCZ board over USB (*untested on a real machine*).
//!
//! The board is 0x9588:0x9899 (Protocol_JCZFiber::GetSupportedUSBIDs 0x100a65d40). A single
//! command is 12 bytes out (Protocol_JCZFiber_Thread::SendCommand_ReadResponse 0x100a70d80)
//! and 8 bytes back; a job is list commands in packets of 256 (devicetypes::jcz_packets). The
//! endpoints (0x02 out, 0x88 in) and the order of the start-up commands come from the openly
//! documented protocol, not from the original.

use crate::devicetypes::{JczCmd, jcz, jcz_bytes};
use futures_lite::future::block_on;
use std::time::{Duration, Instant};

pub const VID: u16 = 0x9588;
pub const PID: u16 = 0x9899;
const EP_OUT: u8 = 0x02;
const EP_IN: u8 = 0x88;
/// The longest wait for the board to take the next packet (*estimated*).
const PACKET_WAIT: Duration = Duration::from_secs(30);

/// Linux: the board's USB node the system last refused for lack of permission, until the window
/// takes it to offer "Consenti l'accesso al laser" (the board is opened on threads of its own).
static DENIED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The refused USB node, once.
pub fn take_denied() -> Option<String> {
    DENIED.lock().ok().and_then(|mut d| d.take())
}

/// Whether `port` is a USB node (a Galvo board) and not a serial port.
pub fn is_usb_node(port: &str) -> bool {
    port.starts_with("/dev/bus/usb/")
}

/// The USB node of a device on Linux.
#[cfg(any(target_os = "linux", test))]
fn usb_node(bus: u8, address: u8) -> String {
    format!("/dev/bus/usb/{bus:03}/{address:03}")
}

pub struct Board {
    iface: nusb::Interface,
}

impl Board {
    /// The first JCZ board on USB.
    pub fn open() -> Result<Board, String> {
        let info = nusb::list_devices().map_err(|e| e.to_string())?.find(|d| d.vendor_id() == VID && d.product_id() == PID).ok_or_else(|| crate::i18n::tr("Nessuna scheda Galvo JCZ trovata sulle porte USB").to_string())?;
        let dev = info.open().map_err(|e| {
            #[cfg(target_os = "linux")]
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                if let Ok(mut d) = DENIED.lock() {
                    *d = Some(usb_node(info.bus_number(), info.device_address()));
                }
            }
            e.to_string()
        })?;
        let iface = dev.claim_interface(0).map_err(|e| e.to_string())?;
        Ok(Board { iface })
    }

    /// One command and the board's 8-byte answer.
    pub fn command(&self, c: JczCmd) -> Result<Vec<u8>, String> {
        block_on(self.iface.bulk_out(EP_OUT, jcz_bytes(&c).to_vec())).into_result().map_err(|e| e.to_string())?;
        let r = block_on(self.iface.bulk_in(EP_IN, nusb::transfer::RequestBuffer::new(8))).into_result().map_err(|e| e.to_string())?;
        Ok(r)
    }

    fn send_packet(&self, p: Vec<u8>) -> Result<(), String> {
        block_on(self.iface.bulk_out(EP_OUT, p)).into_result().map(|_| ()).map_err(|e| e.to_string())
    }

    /// Wait until the board can take another list packet (status bit 0x20 of byte 6; *estimated*),
    /// or until the wait runs out.
    fn wait_ready(&self) -> Result<(), String> {
        let end = Instant::now() + PACKET_WAIT;
        while Instant::now() < end {
            let r = self.command([jcz::GET_LIST_STATUS, 0, 0, 0, 0, 0])?;
            if r.len() >= 7 && r[6] & 0x20 != 0 {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }
}

/// Run a job: start the board, send the list packet by packet, start it after the first.
pub fn run_job(packets: Vec<Vec<u8>>, progress: impl Fn(usize, usize)) -> Result<(), String> {
    let b = Board::open()?;
    b.command([jcz::GET_VERSION, 0, 0, 0, 0, 0])?;
    b.command([jcz::ENABLE_LASER, 0, 0, 0, 0, 0])?;
    b.command([jcz::RESET_LIST, 0, 0, 0, 0, 0])?;
    let n = packets.len();
    for (i, p) in packets.into_iter().enumerate() {
        b.wait_ready()?;
        b.send_packet(p)?;
        if i == 0 {
            b.command([jcz::EXECUTE_LIST, 0, 0, 0, 0, 0])?;
        }
        progress(i + 1, n);
    }
    b.command([jcz::SET_END_OF_LIST, 0, 0, 0, 0, 0])?;
    Ok(())
}

/// The red-dot pointer's output bit on the board's port (*estimated*: bit 8 on LMC boards).
pub const RED_LIGHT_BIT: u16 = 0x0100;

/// Live framing: the red dot runs round `path` (galvo units, from the shared list so the window
/// can change it while it runs) again and again, until `stop` is set.
pub fn frame_loop(path: std::sync::Arc<std::sync::Mutex<Vec<(u16, u16)>>>, jump_speed: u16, stop: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    let b = Board::open()?;
    b.command([jcz::WRITE_PORT, RED_LIGHT_BIT, 0, 0, 0, 0])?;
    while !stop.load(Ordering::Relaxed) {
        let pts = path.lock().map(|p| p.clone()).unwrap_or_default();
        if pts.len() < 2 {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        let mut list: Vec<JczCmd> = vec![[jcz::READY_MARK, 0, 0, 0, 0, 0], [jcz::JUMP_SPEED, jump_speed, 0, 0, 0, 0]];
        let mut last = pts[0];
        for &(x, y) in pts.iter().chain(std::iter::once(&pts[0])) {
            let dist = ((x as f64 - last.0 as f64).hypot(y as f64 - last.1 as f64)).min(65535.0) as u16;
            list.push([jcz::JUMP_TO, x, y, 0, dist, 0]);
            last = (x, y);
        }
        list.push([jcz::END_OF_LIST, 0, 0, 0, 0, 0]);
        b.command([jcz::RESET_LIST, 0, 0, 0, 0, 0])?;
        for (i, p) in crate::devicetypes::jcz_packets(&list).into_iter().enumerate() {
            b.wait_ready()?;
            b.send_packet(p)?;
            if i == 0 {
                b.command([jcz::EXECUTE_LIST, 0, 0, 0, 0, 0])?;
            }
        }
        b.command([jcz::SET_END_OF_LIST, 0, 0, 0, 0, 0])?;
        b.wait_ready()?;
    }
    b.command([jcz::WRITE_PORT, 0, 0, 0, 0, 0])?;
    Ok(())
}

/// Stop what the board is doing.
pub fn stop() -> Result<(), String> {
    let b = Board::open()?;
    b.command([jcz::STOP_EXECUTE, 0, 0, 0, 0, 0])?;
    b.command([jcz::STOP_LIST, 0, 0, 0, 0, 0])?;
    b.command([jcz::DISABLE_LASER, 0, 0, 0, 0, 0])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usb_nodes() {
        assert_eq!(usb_node(1, 7), "/dev/bus/usb/001/007");
        assert!(is_usb_node(&usb_node(3, 112)));
        assert!(!is_usb_node("/dev/ttyUSB0"));
    }

    /// The access button only helps if the rule names the board this module opens.
    #[test]
    fn udev_rule_covers_the_board() {
        let ids = format!("ATTR{{idVendor}}==\"{VID:04x}\", ATTR{{idProduct}}==\"{PID:04x}\"");
        assert!(crate::laser::LINUX_UDEV_RULE.lines().any(|l| l.starts_with("SUBSYSTEM==\"usb\"") && l.contains(&ids)));
    }
}
