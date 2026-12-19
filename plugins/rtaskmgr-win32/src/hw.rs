//! Сведения об «железе» для страниц «Память», «Диск» и GPU: таблица SMBIOS, запросы к диску, NVML (температура NVIDIA), реестр видеоадаптера.
use std::ptr::null_mut;
use winapi::um::{
    fileapi::{CreateFileW, GetDiskFreeSpaceExW, OPEN_EXISTING},
    handleapi::{CloseHandle, INVALID_HANDLE_VALUE},
    ioapiset::DeviceIoControl,
    libloaderapi::{GetProcAddress, LoadLibraryW},
    winnt::{FILE_SHARE_READ, FILE_SHARE_WRITE},
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

// ======================= память: SMBIOS =======================
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Dimm {
    pub size_mb: u64,
    pub form: &'static str,
    pub kind: &'static str,
    pub speed: u16,     // МТ/с по паспорту модуля
    pub cfg_speed: u16, // МТ/с, на которой модуль реально работает
    pub locator: String,
    pub mfr: String,
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct MemHw {
    pub dimms: Vec<Dimm>,
    pub slots: u32,
}

impl MemHw {
    pub fn installed_mb(&self) -> u64 {
        self.dimms.iter().map(|d| d.size_mb).sum()
    }
    pub fn kind(&self) -> &'static str {
        self.dimms.first().map_or("", |d| d.kind)
    }
    pub fn speed(&self) -> u16 {
        self.dimms.iter().map(|d| if d.cfg_speed > 0 { d.cfg_speed } else { d.speed }).max().unwrap_or(0)
    }
    pub fn form(&self) -> &'static str {
        self.dimms.first().map_or("", |d| d.form)
    }
}

fn form_name(v: u8) -> &'static str {
    match v {
        0x09 => "DIMM",
        0x0C => "RIMM",
        0x0D => "SODIMM",
        0x0F => "FB-DIMM",
        0x03 => "SIMM",
        0x10 => "Die",
        _ => "—",
    }
}

fn kind_name(v: u8) -> &'static str {
    match v {
        0x13 => "DDR",
        0x14 => "DDR2",
        0x18 => "DDR3",
        0x1A => "DDR4",
        0x1B => "LPDDR",
        0x1C => "LPDDR2",
        0x1D => "LPDDR3",
        0x1E => "LPDDR4",
        0x22 => "DDR5",
        0x23 => "LPDDR5",
        _ => "",
    }
}

/// Разбор таблицы SMBIOS (без 8-байтового заголовка RawSMBIOSData): типы 16 (массив памяти) и 17 (модуль памяти).
pub fn parse_smbios(data: &[u8]) -> MemHw {
    let mut hw = MemHw::default();
    let mut i = 0;
    while i + 4 <= data.len() {
        let (ty, l) = (data[i], data[i + 1] as usize);
        if l < 4 || i + l > data.len() {
            break;
        }
        let f = &data[i..i + l];
        // строки идут сразу за форматированной частью и заканчиваются двумя нулями
        let start = i + l;
        let mut j = start;
        while j + 1 < data.len() && !(data[j] == 0 && data[j + 1] == 0) {
            j += 1;
        }
        let strings: Vec<&[u8]> = if j > start { data[start..j].split(|&b| b == 0).collect() } else { vec![] };
        let s = |n: u8| -> String { if n == 0 { String::new() } else { strings.get(n as usize - 1).map(|b| String::from_utf8_lossy(b).trim().to_string()).unwrap_or_default() } };
        let u16_at = |o: usize| if l >= o + 2 { u16::from_le_bytes([f[o], f[o + 1]]) } else { 0 };
        match ty {
            16 => hw.slots += u16_at(0x0D) as u32,
            17 => {
                let raw = u16_at(0x0C);
                let size_mb = match raw {
                    0 | 0xFFFF => 0, // слот пуст / неизвестно
                    0x7FFF => if l >= 0x20 { u32::from_le_bytes([f[0x1C], f[0x1D], f[0x1E], f[0x1F]]) as u64 } else { 0 },
                    r if r & 0x8000 != 0 => (r & 0x7FFF) as u64 / 1024,
                    r => r as u64,
                };
                if size_mb > 0 {
                    hw.dimms.push(Dimm {
                        size_mb,
                        form: form_name(f.get(0x0E).copied().unwrap_or(0)),
                        kind: kind_name(f.get(0x12).copied().unwrap_or(0)),
                        speed: u16_at(0x15),
                        cfg_speed: u16_at(0x20),
                        locator: s(f.get(0x10).copied().unwrap_or(0)),
                        mfr: s(f.get(0x17).copied().unwrap_or(0)),
                    });
                }
            }
            127 => break,
            _ => {}
        }
        i = j + 2;
    }
    hw
}

pub fn memory_hw() -> MemHw {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemFirmwareTable(sig: u32, id: u32, buf: *mut u8, size: u32) -> u32;
    }
    let sig = u32::from_be_bytes(*b"RSMB");
    let size = unsafe { GetSystemFirmwareTable(sig, 0, null_mut(), 0) };
    if size < 8 {
        return MemHw::default();
    }
    let mut buf = vec![0u8; size as usize];
    if unsafe { GetSystemFirmwareTable(sig, 0, buf.as_mut_ptr(), size) } == 0 {
        return MemHw::default();
    }
    let len = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]) as usize;
    parse_smbios(&buf[8..(8 + len).min(buf.len())])
}

// ======================= диск =======================
#[derive(Clone, Default, Debug)]
pub struct DiskInfo {
    pub number: u32,
    pub model: String,
    pub kind: String, // SSD / HDD
    pub bus: String,  // NVMe / SATA / USB ...
    pub capacity: u64,
    pub formatted: u64,
}

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct DiskHealth {
    pub temp_c: Option<i16>,
    pub predict_failure: Option<bool>,
}

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct CpuTopology {
    pub p_cores: u32,
    pub e_cores: u32,
}

#[derive(Clone, Default, Debug)]
pub struct BatteryInfo {
    pub charge_pct: u8,
    pub ac_online: bool,
    pub charging: bool,
    pub remaining_secs: Option<u32>,
    pub design_mwh: Option<u32>,
    pub full_mwh: Option<u32>,
    pub cycles: Option<u32>,
}

impl BatteryInfo {
    pub fn wear_pct(&self) -> Option<f32> {
        let (d, f) = (self.design_mwh?, self.full_mwh?);
        (d > 0).then(|| (100.0 - (f as f32 / d as f32) * 100.0).clamp(0.0, 100.0))
    }
}

fn open_device(path: &str) -> Option<winapi::um::winnt::HANDLE> {
    let h = unsafe { CreateFileW(wide(path).as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, null_mut(), OPEN_EXISTING, 0, null_mut()) };
    (h != INVALID_HANDLE_VALUE).then_some(h)
}

fn open_device_ro(path: &str) -> Option<winapi::um::winnt::HANDLE> {
    let h = unsafe { CreateFileW(wide(path).as_ptr(), winapi::um::winnt::GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, null_mut(), OPEN_EXISTING, 0, null_mut()) };
    (h != INVALID_HANDLE_VALUE).then_some(h)
}

fn ioctl(h: winapi::um::winnt::HANDLE, code: u32, input: &[u8], out: &mut [u8]) -> bool {
    let mut ret = 0u32;
    unsafe { DeviceIoControl(h, code, input.as_ptr() as *mut _, input.len() as u32, out.as_mut_ptr() as *mut _, out.len() as u32, &mut ret, null_mut()) != 0 }
}

fn cstr_at(buf: &[u8], off: u32) -> String {
    if off == 0 || off as usize >= buf.len() {
        return String::new();
    }
    let s = &buf[off as usize..];
    let n = s.iter().position(|&b| b == 0).unwrap_or(s.len());
    String::from_utf8_lossy(&s[..n]).trim().to_string()
}

/// Размер форматированных томов по буквам вида «C: D:», байт.
pub fn volumes_total(letters: &str) -> u64 {
    use winapi::shared::ntdef::ULARGE_INTEGER;
    let mut sum = 0u64;
    for l in letters.split_whitespace() {
        unsafe {
            let (mut a, mut b, mut c): (ULARGE_INTEGER, ULARGE_INTEGER, ULARGE_INTEGER) = (std::mem::zeroed(), std::mem::zeroed(), std::mem::zeroed());
            if GetDiskFreeSpaceExW(wide(&format!(r"{l}\")).as_ptr(), &mut a, &mut b, &mut c) != 0 {
                sum += *b.QuadPart();
            }
        }
    }
    sum
}


/// Сведения о системном диске (на котором лежит C:).
#[cfg(test)] // the app asks per disk number (disk_info_for); the hardware test checks C:
pub fn disk_info() -> DiskInfo {
    let mut number = 0;
    if let Some(v) = open_device(r"\\.\C:") {
        let mut out = [0u8; 64];
        if ioctl(v, 0x0056_0000 /*IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS*/, &[], &mut out) {
            number = u32::from_le_bytes([out[8], out[9], out[10], out[11]]);
        }
        unsafe { CloseHandle(v) };
    }
    disk_info_for(number)
}

/// Модель, тип (SSD/HDD), шина и ёмкость физического диска по его номеру.
pub fn disk_info_for(number: u32) -> DiskInfo {
    let mut d = DiskInfo { number, ..Default::default() };
    if let Some(h) = open_device(&format!(r"\\.\PhysicalDrive{}", d.number)) {
        // STORAGE_PROPERTY_QUERY { PropertyId, QueryType(0 = StandardQuery), 1 байт параметров }
        let query = |prop: u32| -> Vec<u8> {
            let mut q = [0u8; 12];
            q[..4].copy_from_slice(&prop.to_le_bytes());
            let mut out = vec![0u8; 1024];
            if ioctl(h, 0x002D_1400 /*IOCTL_STORAGE_QUERY_PROPERTY*/, &q, &mut out) { out } else { vec![] }
        };
        let dev = query(0); // StorageDeviceProperty
        if dev.len() >= 36 {
            let off = |o: usize| u32::from_le_bytes([dev[o], dev[o + 1], dev[o + 2], dev[o + 3]]);
            let (vendor, product) = (cstr_at(&dev, off(12)), cstr_at(&dev, off(16)));
            d.model = if vendor.is_empty() || product.to_lowercase().starts_with(&vendor.to_lowercase()) { product } else { format!("{vendor} {product}") };
            d.bus = match off(28) {
                17 => "NVMe",
                11 => "SATA",
                7 => "USB",
                8 => "RAID",
                3 => "ATA",
                1 => "SCSI",
                _ => "",
            }
            .into();
        }
        let seek = query(7); // StorageDeviceSeekPenaltyProperty
        if seek.len() >= 9 {
            d.kind = if seek[8] == 0 { "SSD" } else { "HDD" }.into();
        }
        // DISK_GEOMETRY_EX: 24 байта геометрии, затем DiskSize (i64) — размер диска без повышенных прав
        let mut geo = [0u8; 128];
        if ioctl(h, 0x0007_00A0 /*IOCTL_DISK_GET_DRIVE_GEOMETRY_EX*/, &[], &mut geo) {
            d.capacity = i64::from_le_bytes([geo[24], geo[25], geo[26], geo[27], geo[28], geo[29], geo[30], geo[31]]).max(0) as u64;
        }
        unsafe { CloseHandle(h) };
    }
    let (mut free, mut total, mut total_free) = (0u64, 0u64, 0u64);
    unsafe {
        use winapi::shared::ntdef::ULARGE_INTEGER;
        let (mut a, mut b, mut c): (ULARGE_INTEGER, ULARGE_INTEGER, ULARGE_INTEGER) = (std::mem::zeroed(), std::mem::zeroed(), std::mem::zeroed());
        if GetDiskFreeSpaceExW(wide(r"C:\").as_ptr(), &mut a, &mut b, &mut c) != 0 {
            free = *a.QuadPart();
            total = *b.QuadPart();
            total_free = *c.QuadPart();
        }
    }
    let _ = (free, total_free);
    d.formatted = total;
    d
}

/// Разбирает 512-байтную страницу NVMe SMART / Health Information (Log Page 0x02).
pub fn parse_nvme_health(log: &[u8]) -> DiskHealth {
    if log.len() < 6 {
        return DiskHealth::default();
    }
    let crit = log[0];
    let kelvin = u16::from_le_bytes([log[1], log[2]]) as i32;
    let c = kelvin - 273;
    DiskHealth {
        temp_c: (-20..=120).contains(&c).then_some(c as i16),
        predict_failure: Some((crit & 0x1F) != 0),
    }
}

/// Читает температуру и прогноз SMART физического диска без сторонних драйверов.
pub fn disk_health(number: u32) -> DiskHealth {
    let mut out = DiskHealth::default();
    let path = format!(r"\\.\PhysicalDrive{number}");
    if let Some(h) = open_device(&path) {
        let mut q = [0u8; 12];
        q[..4].copy_from_slice(&54u32.to_le_bytes()); // StorageDeviceTemperatureProperty
        let mut buf = [0u8; 256];
        if ioctl(h, 0x002D_1400 /*IOCTL_STORAGE_QUERY_PROPERTY*/, &q, &mut buf) {
            let count = u16::from_le_bytes([buf[12], buf[13]]);
            if count > 0 {
                let t = i16::from_le_bytes([buf[26], buf[27]]);
                if (-20..=120).contains(&t) {
                    out.temp_c = Some(t);
                }
            }
        }
        unsafe { CloseHandle(h) };
    }
    if let Some(h) = open_device_ro(&path) {
        // NVMe Log Page 0x02 (через StorageDeviceProtocolSpecificProperty / StorageAdapterProtocolSpecificProperty)
        for prop_id in [50u32, 49u32] {
            let mut pkt = vec![0u8; 8 + 40 + 512];
            pkt[..4].copy_from_slice(&prop_id.to_le_bytes());
            // QueryType = 0; STORAGE_PROTOCOL_SPECIFIC_DATA starts at offset 8
            pkt[8..12].copy_from_slice(&3u32.to_le_bytes());   // ProtocolTypeNvme
            pkt[12..16].copy_from_slice(&2u32.to_le_bytes());  // NVMeDataTypeLogPage
            pkt[16..20].copy_from_slice(&2u32.to_le_bytes());  // Log Page 0x02 (Health Info)
            pkt[24..28].copy_from_slice(&40u32.to_le_bytes()); // ProtocolDataOffset
            pkt[28..32].copy_from_slice(&512u32.to_le_bytes()); // ProtocolDataLength
            let mut resp = vec![0u8; 8 + 40 + 512];
            if ioctl(h, 0x002D_1400, &pkt, &mut resp) && resp.len() >= 48 + 6 {
                let nh = parse_nvme_health(&resp[48..]);
                if nh.temp_c.is_some() || nh.predict_failure.is_some() {
                    out.temp_c = out.temp_c.or(nh.temp_c);
                    out.predict_failure = out.predict_failure.or(nh.predict_failure);
                    break;
                }
            }
        }
        if out.predict_failure.is_none() {
            let mut buf = [0u8; 516];
            if ioctl(h, 0x002D_1100 /*IOCTL_STORAGE_PREDICT_FAILURE*/, &[], &mut buf) {
                let fail = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
                out.predict_failure = Some(fail != 0);
            }
        }
        unsafe { CloseHandle(h) };
    }
    out
}

/// Разделяет физические ядра на производительные (P) и энергоэффективные (E) по EfficiencyClass.
pub fn parse_core_topology(buf: &[u8]) -> CpuTopology {
    let mut effs: Vec<u8> = vec![];
    let mut off = 0usize;
    while off + 10 <= buf.len() {
        let rel = u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]);
        let sz = u32::from_le_bytes([buf[off + 4], buf[off + 5], buf[off + 6], buf[off + 7]]) as usize;
        if sz < 10 || off + sz > buf.len() {
            break;
        }
        if rel == 0 {
            // RelationProcessorCore: byte 9 = EfficiencyClass
            effs.push(buf[off + 9]);
        }
        off += sz;
    }
    if effs.is_empty() {
        return CpuTopology::default();
    }
    let max_eff = *effs.iter().max().unwrap_or(&0);
    let min_eff = *effs.iter().min().unwrap_or(&0);
    if max_eff == min_eff {
        CpuTopology { p_cores: effs.len() as u32, e_cores: 0 }
    } else {
        let p = effs.iter().filter(|&&e| e == max_eff).count() as u32;
        CpuTopology { p_cores: p, e_cores: effs.len() as u32 - p }
    }
}

pub fn cpu_core_topology() -> CpuTopology {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLogicalProcessorInformationEx(rel: u32, buf: *mut u8, len: *mut u32) -> i32;
    }
    let mut len = 0u32;
    unsafe { GetLogicalProcessorInformationEx(0, null_mut(), &mut len) };
    if len < 10 {
        return CpuTopology::default();
    }
    let mut buf = vec![0u8; len as usize];
    if unsafe { GetLogicalProcessorInformationEx(0, buf.as_mut_ptr(), &mut len) } == 0 {
        return CpuTopology::default();
    }
    buf.truncate(len as usize);
    parse_core_topology(&buf)
}

#[repr(C)]
struct SystemPowerStatus {
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
    system_status_flag: u8,
    battery_life_time: u32,
    battery_full_life_time: u32,
}

#[repr(C)]
struct BatteryQueryInfo {
    battery_tag: u32,
    information_level: u32,
    at_rate: i32,
}

/// Сведения о батарее ноутбука (None на настольном ПК без батареи).
pub fn battery_info() -> Option<BatteryInfo> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemPowerStatus(lp: *mut SystemPowerStatus) -> i32;
    }
    let mut sps: SystemPowerStatus = unsafe { std::mem::zeroed() };
    if unsafe { GetSystemPowerStatus(&mut sps) } == 0 {
        return None;
    }
    if (sps.battery_flag & 128) != 0 || sps.battery_flag == 255 || sps.battery_life_percent > 100 {
        return None;
    }
    let mut info = BatteryInfo {
        charge_pct: sps.battery_life_percent,
        ac_online: sps.ac_line_status == 1,
        charging: (sps.battery_flag & 8) != 0,
        remaining_secs: (sps.battery_life_time != u32::MAX && sps.battery_life_time > 0).then_some(sps.battery_life_time),
        design_mwh: None,
        full_mwh: None,
        cycles: None,
    };

    // Дополнительно читаем износ и циклы через интерфейс батареи (работает без прав администратора)
    use winapi::{
        shared::guiddef::GUID,
        um::setupapi::*,
    };
    let guid = GUID {
        Data1: 0x7263_1E54,
        Data2: 0x78A4,
        Data3: 0x11D0,
        Data4: [0xBC, 0xF7, 0x00, 0xAA, 0x00, 0xB7, 0xB3, 0x2A],
    };
    unsafe {
        let devinfo = SetupDiGetClassDevsW(&guid, std::ptr::null(), null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
        if !devinfo.is_null() && devinfo != INVALID_HANDLE_VALUE {
            let mut iface: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
            iface.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
            if SetupDiEnumDeviceInterfaces(devinfo, null_mut(), &guid, 0, &mut iface) != 0 {
                let mut req = 0u32;
                SetupDiGetDeviceInterfaceDetailW(devinfo, &mut iface, null_mut(), 0, &mut req, null_mut());
                if req >= 8 {
                    let mut det = vec![0u8; req as usize];
                    let cb = if std::mem::size_of::<usize>() == 8 { 8u32 } else { 6u32 };
                    det[..4].copy_from_slice(&cb.to_le_bytes());
                    if SetupDiGetDeviceInterfaceDetailW(devinfo, &mut iface, det.as_mut_ptr() as *mut _, req, &mut req, null_mut()) != 0 {
                        let path_ptr = det.as_ptr().add(4) as *const u16;
                        let h = CreateFileW(path_ptr, winapi::um::winnt::GENERIC_READ | winapi::um::winnt::GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, null_mut(), OPEN_EXISTING, 0, null_mut());
                        if h != INVALID_HANDLE_VALUE {
                            let wait = 0u32;
                            let mut tag = [0u8; 4];
                            if ioctl(h, 0x0029_4040 /*IOCTL_BATTERY_QUERY_TAG*/, &wait.to_le_bytes(), &mut tag) {
                                let btag = u32::from_le_bytes(tag);
                                if btag != 0 {
                                    let bqi = BatteryQueryInfo { battery_tag: btag, information_level: 0, at_rate: 0 };
                                    let in_bytes = std::slice::from_raw_parts(&bqi as *const _ as *const u8, std::mem::size_of::<BatteryQueryInfo>());
                                    let mut bi = [0u8; 36];
                                    if ioctl(h, 0x0029_4044 /*IOCTL_BATTERY_QUERY_INFORMATION*/, in_bytes, &mut bi) {
                                        let d = u32::from_le_bytes([bi[12], bi[13], bi[14], bi[15]]);
                                        let f = u32::from_le_bytes([bi[16], bi[17], bi[18], bi[19]]);
                                        let c = u32::from_le_bytes([bi[32], bi[33], bi[34], bi[35]]);
                                        if d > 0 { info.design_mwh = Some(d); }
                                        if f > 0 { info.full_mwh = Some(f); }
                                        if c > 0 { info.cycles = Some(c); }
                                    }
                                }
                            }
                            CloseHandle(h);
                        }
                    }
                }
            }
            SetupDiDestroyDeviceInfoList(devinfo);
        }
    }
    Some(info)
}

// ======================= GPU: реестр и NVML =======================
#[derive(Clone, Default, Debug)]
pub struct GpuReg {
    pub driver_version: String,
    pub driver_date: String,
    pub vram: u64, // выделенная память, байт
}

pub fn gpu_registry(name: &str) -> GpuReg {
    use winapi::um::winreg::{RegGetValueW, HKEY_LOCAL_MACHINE};
    let class = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let get_str = |sub: &str, val: &str| -> Option<String> {
        let (s, v) = (wide(sub), wide(val));
        let mut buf = vec![0u16; 256];
        let mut size = (buf.len() * 2) as u32;
        let rc = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, s.as_ptr(), v.as_ptr(), 0x2, null_mut(), buf.as_mut_ptr() as *mut _, &mut size) };
        (rc == 0).then(|| String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]))
    };
    for i in 0..8 {
        let sub = format!(r"{class}\{i:04}");
        if get_str(&sub, "DriverDesc").as_deref() == Some(name) {
            let (s, v) = (wide(&sub), wide("HardwareInformation.qwMemorySize"));
            let (mut q, mut size) = (0u64, 8u32);
            let rc = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, s.as_ptr(), v.as_ptr(), 0xFFFF /*RRF_RT_ANY: у NVIDIA значение хранится как бинарное, у других — как QWORD*/, null_mut(), &mut q as *mut u64 as *mut _, &mut size) };
            return GpuReg { driver_version: get_str(&sub, "DriverVersion").unwrap_or_default(), driver_date: get_str(&sub, "DriverDate").unwrap_or_default(), vram: if rc == 0 { q } else { 0 } };
        }
    }
    GpuReg::default()
}

/// NVML (драйвер NVIDIA): температура и память видеокарты. Подгружается динамически; без NVIDIA — None.
pub struct Nvml {
    device: usize,
    get_temp: unsafe extern "C" fn(usize, u32, *mut u32) -> i32,
}

#[repr(C)]
struct NvmlMemory {
    total: u64,
    free: u64,
    used: u64,
}

impl Nvml {
    pub fn new() -> Option<Nvml> {
        unsafe {
            let mut lib = LoadLibraryW(wide("nvml.dll").as_ptr());
            if lib.is_null() {
                lib = LoadLibraryW(wide(r"C:\Program Files\NVIDIA Corporation\NVSMI\nvml.dll").as_ptr());
            }
            if lib.is_null() {
                return None;
            }
            let sym = |n: &str| GetProcAddress(lib, format!("{n}\0").as_ptr() as *const i8);
            let (init, by_index, temp) = (sym("nvmlInit_v2"), sym("nvmlDeviceGetHandleByIndex_v2"), sym("nvmlDeviceGetTemperature"));
            if init.is_null() || by_index.is_null() || temp.is_null() {
                return None;
            }
            let init: unsafe extern "C" fn() -> i32 = std::mem::transmute(init);
            let by_index: unsafe extern "C" fn(u32, *mut usize) -> i32 = std::mem::transmute(by_index);
            if init() != 0 {
                return None;
            }
            let mut device = 0usize;
            if by_index(0, &mut device) != 0 {
                return None;
            }
            Some(Nvml { device, get_temp: std::mem::transmute::<winapi::shared::minwindef::FARPROC, unsafe extern "C" fn(usize, u32, *mut u32) -> i32>(temp) })
        }
    }

    /// Температура ядра GPU, °C.
    pub fn temp(&self) -> Option<u32> {
        let mut t = 0u32;
        (unsafe { (self.get_temp)(self.device, 0 /*NVML_TEMPERATURE_GPU*/, &mut t) } == 0).then_some(t)
    }
}

#[allow(dead_code)]
fn _size_check() -> usize {
    std::mem::size_of::<NvmlMemory>()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Синтетическая таблица: массив памяти на 2 слота + два модуля (один пустой слот не считается).
    fn table() -> Vec<u8> {
        let mut t = vec![];
        // Type 16, длина 0x17
        let mut a = vec![0u8; 0x17];
        a[0] = 16;
        a[1] = 0x17;
        a[0x0D] = 2;
        t.extend(a);
        t.extend([0, 0]);
        // Type 17, DDR5 SODIMM 16 ГБ, 5600/5600, с двумя строками
        let mut m = vec![0u8; 0x22];
        m[0] = 17;
        m[1] = 0x22;
        m[0x0C] = 0x00;
        m[0x0D] = 0x40; // 16384 МБ
        m[0x0E] = 0x0D;
        m[0x10] = 1;
        m[0x12] = 0x22;
        m[0x15] = 0xE0;
        m[0x16] = 0x15; // 5600
        m[0x17] = 2;
        m[0x20] = 0xE0;
        m[0x21] = 0x15;
        t.extend(m);
        t.extend(b"DIMM A\0Samsung\0\0");
        // пустой слот
        let mut e = vec![0u8; 0x22];
        e[0] = 17;
        e[1] = 0x22;
        t.extend(e);
        t.extend([0, 0]);
        // Type 127 — конец таблицы
        t.extend([127, 4, 0, 0, 0, 0]);
        t
    }

    #[test]
    fn smbios_parser_reads_modules_slots_and_strings() {
        let hw = parse_smbios(&table());
        assert_eq!(hw.slots, 2);
        assert_eq!(hw.dimms.len(), 1, "пустой слот не считается модулем");
        let d = &hw.dimms[0];
        assert_eq!((d.size_mb, d.form, d.kind, d.speed, d.cfg_speed), (16384, "SODIMM", "DDR5", 5600, 5600));
        assert_eq!((d.locator.as_str(), d.mfr.as_str()), ("DIMM A", "Samsung"));
        assert_eq!(hw.installed_mb(), 16384);
    }

    #[test]
    fn smbios_parser_survives_garbage() {
        assert_eq!(parse_smbios(&[]), MemHw::default());
        assert_eq!(parse_smbios(&[17, 200, 0, 0, 1, 2, 3]), MemHw::default());
    }

    #[test]
    fn nvme_health_log_parses_temperature_and_warning() {
        let mut log = [0u8; 512];
        log[0] = 0; // no critical warning
        log[1..3].copy_from_slice(&315u16.to_le_bytes()); // 315 K = 42 C
        assert_eq!(parse_nvme_health(&log), DiskHealth { temp_c: Some(42), predict_failure: Some(false) });
        log[0] = 2; // temperature threshold exceeded
        assert_eq!(parse_nvme_health(&log).predict_failure, Some(true));
    }

    #[test]
    fn core_topology_splits_hybrid_efficiency_classes() {
        let mut buf = vec![];
        // Two P-cores (eff=1) + four E-cores (eff=0), each record 48 bytes
        for eff in [1u8, 1, 0, 0, 0, 0] {
            let mut rec = [0u8; 48];
            rec[4..8].copy_from_slice(&48u32.to_le_bytes());
            rec[9] = eff;
            buf.extend_from_slice(&rec);
        }
        assert_eq!(parse_core_topology(&buf), CpuTopology { p_cores: 2, e_cores: 4 });
    }

    #[test]
    fn real_hardware_is_readable() {
        if std::env::var_os("CI").is_some() {
            return; // GitHub's VMs vary: virtual disks without a type, no GPU memory; this checks real machines
        }
        let m = memory_hw();
        assert!(m.installed_mb() >= 1024, "память из SMBIOS: {m:?}");
        assert!(m.slots >= m.dimms.len() as u32);
        let d = disk_info();
        assert!(d.capacity > 10_000_000_000 && d.formatted > 10_000_000_000, "{d:?}");
        assert!(!d.model.is_empty(), "{d:?}");
        assert!(d.kind == "SSD" || d.kind == "HDD", "{d:?}");
        eprintln!("RAM: {:?}\nDISK: {:?}\nDISK_HEALTH: {:?}\nTOPO: {:?}\nBAT: {:?}", m, d, disk_health(0), cpu_core_topology(), battery_info());
        let name = crate::perf::static_info().gpu_name;
        let g = gpu_registry(&name);
        eprintln!("GPU reg: {:?}", g);
        if !name.is_empty() {
            assert!(!g.driver_version.is_empty(), "{g:?}");
        }
        if let Some(n) = Nvml::new() {
            let t = n.temp().expect("температура");
            assert!((15..=110).contains(&t), "t={t}");
            eprintln!("GPU temp: {t} °C");
        }
    }
}
