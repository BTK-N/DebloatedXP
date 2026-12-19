//! Активные TCP/UDP соединения и открытые порты (по запросу через iphlpapi, 0 Б в фоне на других вкладках).
use std::{
    collections::HashMap,
    net::{Ipv4Addr, Ipv6Addr},
};
use crate::data::Proc;

const AF_INET: u32 = 2;
const AF_INET6: u32 = 23;
const TCP_TABLE_OWNER_PID_ALL: u32 = 5;
const UDP_TABLE_OWNER_PID: u32 = 1;
const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
const MIB_TCP_STATE_DELETE_TCB: u32 = 12;

#[repr(C)]
#[derive(Clone, Copy)]
struct MibTcpRowOwnerPid {
    state: u32,
    local_addr: u32,
    local_port: u32,
    remote_addr: u32,
    remote_port: u32,
    owning_pid: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MibTcp6RowOwnerPid {
    local_addr: [u8; 16],
    local_scope_id: u32,
    local_port: u32,
    remote_addr: [u8; 16],
    remote_scope_id: u32,
    remote_port: u32,
    state: u32,
    owning_pid: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MibUdpRowOwnerPid {
    local_addr: u32,
    local_port: u32,
    owning_pid: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MibUdp6RowOwnerPid {
    local_addr: [u8; 16],
    local_scope_id: u32,
    local_port: u32,
    owning_pid: u32,
}

#[repr(C)]
struct MibTcpRow {
    state: u32,
    local_addr: u32,
    local_port: u32,
    remote_addr: u32,
    remote_port: u32,
}

#[link(name = "iphlpapi")]
unsafe extern "system" {
    fn GetExtendedTcpTable(
        table: *mut u8,
        size: *mut u32,
        order: i32,
        af: u32,
        class: u32,
        reserved: u32,
    ) -> u32;
    fn GetExtendedUdpTable(
        table: *mut u8,
        size: *mut u32,
        order: i32,
        af: u32,
        class: u32,
        reserved: u32,
    ) -> u32;
    fn SetTcpEntry(row: *mut MibTcpRow) -> u32;
}

#[derive(Clone, Debug)]
pub struct Conn {
    pub proto: &'static str,
    pub pid: u32,
    pub proc_name: String,
    pub local_ip: String,
    pub local_port: u16,
    pub remote_ip: String,
    pub remote_port: u16,
    pub state: &'static str,
    pub raw_v4: Option<(u32, u32, u32, u32)>,
}

impl Conn {
    pub fn key(&self) -> String {
        format!("{}:{}:{}:{}:{}:{}", self.proto, self.pid, self.local_ip, self.local_port, self.remote_ip, self.remote_port)
    }

    pub fn local_endpoint(&self) -> String {
        format_ep(&self.local_ip, self.local_port)
    }

    pub fn remote_endpoint(&self) -> String {
        if self.proto.starts_with("UDP") || (self.remote_port == 0 && (self.remote_ip == "0.0.0.0" || self.remote_ip == "::")) {
            "*:*".into()
        } else {
            format_ep(&self.remote_ip, self.remote_port)
        }
    }
}

fn format_ep(ip: &str, port: u16) -> String {
    if ip.contains(':') { format!("[{ip}]:{port}") } else { format!("{ip}:{port}") }
}

pub fn tcp_state_name(s: u32) -> &'static str {
    match s {
        1 => "CLOSED",
        2 => "LISTEN",
        3 => "SYN_SENT",
        4 => "SYN_RCVD",
        5 => "ESTABLISHED",
        6 => "FIN_WAIT1",
        7 => "FIN_WAIT2",
        8 => "CLOSE_WAIT",
        9 => "CLOSING",
        10 => "LAST_ACK",
        11 => "TIME_WAIT",
        12 => "DELETE_TCB",
        _ => "?",
    }
}

fn fetch_table(is_tcp: bool, af: u32, class: u32) -> Vec<u8> {
    let mut size = 0u32;
    let call = |buf: *mut u8, sz: *mut u32| unsafe {
        if is_tcp {
            GetExtendedTcpTable(buf, sz, 0, af, class, 0)
        } else {
            GetExtendedUdpTable(buf, sz, 0, af, class, 0)
        }
    };
    let rc = call(std::ptr::null_mut(), &mut size);
    if rc != ERROR_INSUFFICIENT_BUFFER && rc != 0 || size < 4 {
        return vec![];
    }
    let mut buf = vec![0u8; size as usize + 64];
    for _ in 0..3 {
        size = buf.len() as u32;
        let rc = call(buf.as_mut_ptr(), &mut size);
        if rc == 0 {
            buf.truncate(size as usize);
            return buf;
        }
        if rc == ERROR_INSUFFICIENT_BUFFER {
            buf.resize(size as usize + 64, 0);
            continue;
        }
        return vec![];
    }
    vec![]
}

unsafe fn read_entries<T: Copy>(buf: &[u8]) -> Vec<T> {
    if buf.len() < 4 {
        return vec![];
    }
    let n = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
    let elem = std::mem::size_of::<T>();
    let avail = (buf.len() - 4) / elem;
    let take = n.min(avail);
    let mut out = Vec::with_capacity(take);
    let base = unsafe { buf.as_ptr().add(4) };
    for i in 0..take {
        out.push(unsafe { std::ptr::read_unaligned(base.add(i * elem) as *const T) });
    }
    out
}

fn port_from_dw(v: u32) -> u16 {
    u16::from_be((v & 0xFFFF) as u16)
}

fn v4_str(addr: u32) -> String {
    Ipv4Addr::from(addr.to_ne_bytes()).to_string()
}

/// Читает текущие TCP/UDP (v4 и v6) сокеты с привязкой к имени процесса.
pub fn snapshot(procs: &[Proc]) -> Vec<Conn> {
    let mut names: HashMap<u32, &str> = HashMap::with_capacity(procs.len() + 2);
    names.insert(0, "System Idle Process");
    names.insert(4, "System");
    for p in procs {
        names.entry(p.pid).or_insert(p.name.as_str());
    }
    let proc_name = |pid: u32| names.get(&pid).map(|&s| s.to_string()).unwrap_or_else(|| format!("PID {pid}"));

    let mut out = vec![];
    for r in unsafe { read_entries::<MibTcpRowOwnerPid>(&fetch_table(true, AF_INET, TCP_TABLE_OWNER_PID_ALL)) } {
        out.push(Conn {
            proto: "TCP",
            pid: r.owning_pid,
            proc_name: proc_name(r.owning_pid),
            local_ip: v4_str(r.local_addr),
            local_port: port_from_dw(r.local_port),
            remote_ip: v4_str(r.remote_addr),
            remote_port: port_from_dw(r.remote_port),
            state: tcp_state_name(r.state),
            raw_v4: Some((r.local_addr, r.local_port, r.remote_addr, r.remote_port)),
        });
    }
    for r in unsafe { read_entries::<MibTcp6RowOwnerPid>(&fetch_table(true, AF_INET6, TCP_TABLE_OWNER_PID_ALL)) } {
        out.push(Conn {
            proto: "TCP6",
            pid: r.owning_pid,
            proc_name: proc_name(r.owning_pid),
            local_ip: Ipv6Addr::from(r.local_addr).to_string(),
            local_port: port_from_dw(r.local_port),
            remote_ip: Ipv6Addr::from(r.remote_addr).to_string(),
            remote_port: port_from_dw(r.remote_port),
            state: tcp_state_name(r.state),
            raw_v4: None,
        });
    }
    for r in unsafe { read_entries::<MibUdpRowOwnerPid>(&fetch_table(false, AF_INET, UDP_TABLE_OWNER_PID)) } {
        out.push(Conn {
            proto: "UDP",
            pid: r.owning_pid,
            proc_name: proc_name(r.owning_pid),
            local_ip: v4_str(r.local_addr),
            local_port: port_from_dw(r.local_port),
            remote_ip: String::new(),
            remote_port: 0,
            state: "-",
            raw_v4: None,
        });
    }
    for r in unsafe { read_entries::<MibUdp6RowOwnerPid>(&fetch_table(false, AF_INET6, UDP_TABLE_OWNER_PID)) } {
        out.push(Conn {
            proto: "UDP6",
            pid: r.owning_pid,
            proc_name: proc_name(r.owning_pid),
            local_ip: Ipv6Addr::from(r.local_addr).to_string(),
            local_port: port_from_dw(r.local_port),
            remote_ip: String::new(),
            remote_port: 0,
            state: "-",
            raw_v4: None,
        });
    }
    out
}

/// Закрывает TCP IPv4 соединение (требуются права администратора).
pub fn close_tcp_v4(raw: (u32, u32, u32, u32)) -> Result<(), u32> {
    let mut row = MibTcpRow {
        state: MIB_TCP_STATE_DELETE_TCB,
        local_addr: raw.0,
        local_port: raw.1,
        remote_addr: raw.2,
        remote_port: raw.3,
    };
    let rc = unsafe { SetTcpEntry(&mut row) };
    if rc == 0 { Ok(()) } else { Err(rc) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn snapshot_sees_own_listening_tcp_socket() {
        let sock = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = sock.local_addr().unwrap().port();
        let pid = std::process::id();
        let list = snapshot(&[]);
        assert!(
            list.iter().any(|c| c.proto == "TCP" && c.pid == pid && c.local_ip == "127.0.0.1" && c.local_port == port && c.state == "LISTEN"),
            "listening port {port} for PID {pid} not found in {} connections",
            list.len()
        );
    }
}
