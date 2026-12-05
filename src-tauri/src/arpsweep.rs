//! Balayage ARP hors plage, via Npcap.
//!
//! Un appareil en IP fixe dans une autre plage que le PC (ex. un Digi en 10.0.0.50 sur
//! un réseau 192.168.1.x) ne répond ni au ping ni au scan, car Windows envoie ces
//! paquets à la passerelle. Mais tout appareil IP répond à une requête ARP qui demande
//! sa propre adresse, quelle que soit sa plage : c'est un broadcast de niveau 2 que
//! le switch lui livre toujours.
//!
//! Sonar construit donc lui-même ces requêtes ARP et les envoie sur la carte réseau
//! par Npcap (wpcap.dll, chargée à l'exécution : Sonar démarre sans Npcap, seule
//! cette recherche en a besoin). Un second handle capture les réponses ARP.
//!
//! Les adresses sont envoyées dans un ordre qui teste d'abord les fins d'adresse les
//! plus courantes (.1, .254, .100, .10...) de chaque /24 : un appareil configuré à la
//! main apparaît en général dans les premières secondes.

use std::net::Ipv4Addr;

/// Plages balayées par défaut : tout l'espace privé (RFC 1918) et le lien local (APIPA),
/// soit 17 956 864 adresses. L'adresse d'usine Moxa (192.168.127.254) en fait partie.
pub const DEFAULT_RANGES: &[&str] = &["192.168.0.0/16", "169.254.0.0/16", "172.16.0.0/12", "10.0.0.0/8"];
/// Deux /8 au plus : au-delà, même à plein débit, le balayage dure des heures.
pub const MAX_ADDRESSES: u64 = 1 << 25;
pub const NPCAP_URL: &str = "https://npcap.com/#download";

/// Une plage `début..=fin` d'adresses IPv4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub first: u32,
    pub last: u32,
}

impl Range {
    pub fn len(&self) -> u64 {
        (self.last - self.first) as u64 + 1
    }
}

/// Parse `10.0.0.0/16`, `192.168.127.254` ou `10.1.0.1-10.1.3.254`.
pub fn parse_range(s: &str) -> Result<Range, String> {
    let s = s.trim();
    let bad = || format!("Plage invalide : « {s} » (exemples : 10.0.0.0/16, 192.168.127.254, 10.1.0.1-10.1.3.254)");
    let ip = |t: &str| t.trim().parse::<Ipv4Addr>().map(u32::from).map_err(|_| bad());
    if let Some((a, b)) = s.split_once('/') {
        let len: u32 = b.trim().parse().map_err(|_| bad())?;
        if !(8..=32).contains(&len) {
            return Err(format!("Plage « {s} » : préfixe /{len} non accepté (de /8 à /32)."));
        }
        let mask = if len == 32 { u32::MAX } else { !(u32::MAX >> len) };
        let base = ip(a)? & mask;
        return Ok(Range { first: base, last: base | !mask });
    }
    if let Some((a, b)) = s.split_once('-') {
        let (first, last) = (ip(a)?, ip(b)?);
        if last < first {
            return Err(bad());
        }
        return Ok(Range { first, last });
    }
    let one = ip(s)?;
    Ok(Range { first: one, last: one })
}

/// Parse une liste de plages séparées par des virgules, espaces ou retours à la ligne.
pub fn parse_ranges(list: &[String]) -> Result<Vec<Range>, String> {
    let ranges: Vec<Range> = list
        .iter()
        .flat_map(|l| l.split([',', ';', '\n', ' ']))
        .filter(|t| !t.trim().is_empty())
        .map(parse_range)
        .collect::<Result<_, _>>()?;
    if ranges.is_empty() {
        return Err("Aucune plage à balayer.".into());
    }
    let total: u64 = ranges.iter().map(Range::len).sum();
    if total > MAX_ADDRESSES {
        return Err(format!(
            "{total} adresses à balayer : c'est trop (maximum {MAX_ADDRESSES}, soit deux /8). Réduisez les plages."
        ));
    }
    Ok(ranges)
}

/// Rang d'une fin d'adresse : les valeurs que l'on donne à la main passent en premier.
fn octet_rank(o: u8) -> u16 {
    const COMMON: [u8; 24] = [
        1, 254, 100, 10, 2, 200, 50, 20, 253, 250, 11, 101, 3, 5, 99, 150, 30, 40, 251, 252, 4, 12, 110, 120,
    ];
    match COMMON.iter().position(|&c| c == o) {
        Some(p) => p as u16,
        None if o == 0 || o == 255 => 400,
        None => 100 + o as u16,
    }
}

/// Les adresses à interroger, sans doublon, générées à la demande : 18 millions
/// d'adresses ne tiennent pas en mémoire sans y laisser 70 Mo.
///
/// Ordre d'envoi : fin d'adresse par fin d'adresse (.1 de chaque /24, puis .254, .100…),
/// les petites plages avant les grandes. Un 192.168.x.1 sort donc en quelques secondes,
/// même quand tout 10.0.0.0/8 est à balayer derrière.
pub struct Targets {
    ranges: Vec<Range>,
    len: u64,
}

impl Targets {
    pub fn new(ranges: &[Range]) -> Self {
        let mut sorted = ranges.to_vec();
        sorted.sort_by_key(|r| r.first);
        let mut merged: Vec<Range> = Vec::new();
        for r in sorted {
            match merged.last_mut() {
                Some(m) if r.first as u64 <= m.last as u64 + 1 => m.last = m.last.max(r.last),
                _ => merged.push(r),
            }
        }
        merged.sort_by_key(|r| (r.len(), r.first));
        let len = merged.iter().map(Range::len).sum();
        Targets { ranges: merged, len }
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        let mut endings: Vec<u8> = (0..=255).collect();
        endings.sort_by_key(|&o| (octet_rank(o), o));
        endings.into_iter().flat_map(move |o| {
            self.ranges.iter().flat_map(move |r| {
                let r = *r;
                ((r.first >> 8)..=(r.last >> 8)).map(move |b| (b << 8) | o as u32).filter(move |ip| (r.first..=r.last).contains(ip))
            })
        })
    }
}

/// Trame Ethernet de 60 octets : requête ARP « qui a `target` ? » venant de `src_mac`/`src_ip`.
pub fn build_arp_request(src_mac: [u8; 6], src_ip: Ipv4Addr, target: Ipv4Addr) -> [u8; 60] {
    let mut f = [0u8; 60];
    f[0..6].copy_from_slice(&[0xff; 6]);
    f[6..12].copy_from_slice(&src_mac);
    f[12..14].copy_from_slice(&[0x08, 0x06]);
    f[14..22].copy_from_slice(&[0x00, 0x01, 0x08, 0x00, 0x06, 0x04, 0x00, 0x01]);
    f[22..28].copy_from_slice(&src_mac);
    f[28..32].copy_from_slice(&src_ip.octets());
    // f[32..38] : MAC cible inconnue, à zéro
    f[38..42].copy_from_slice(&target.octets());
    f
}

/// Lit une réponse ARP dans une trame Ethernet : `(IP, MAC)` de l'émetteur.
pub fn parse_arp_reply(frame: &[u8]) -> Option<(Ipv4Addr, [u8; 6])> {
    if frame.len() < 42 || frame[12..14] != [0x08, 0x06] || frame[20..22] != [0x00, 0x02] {
        return None;
    }
    let mac: [u8; 6] = frame[22..28].try_into().ok()?;
    let ip = Ipv4Addr::new(frame[28], frame[29], frame[30], frame[31]);
    if ip.is_unspecified() || mac.iter().all(|&b| b == 0) || mac[0] & 1 == 1 {
        return None;
    }
    Some((ip, mac))
}

/// Carte réseau utilisable pour le balayage.
#[derive(Debug, Clone)]
pub struct Adapter {
    /// GUID de l'interface, ex. `{89977808-...}`.
    pub guid: String,
    pub name: String,
    pub mac: [u8; 6],
    /// Adresses IPv4 et longueur de préfixe.
    pub ipv4: Vec<(Ipv4Addr, u8)>,
    pub has_gateway: bool,
    /// Ethernet (6) ou Wi-Fi (71).
    pub if_type: u32,
}

impl Adapter {
    /// L'adresse `ip` est-elle dans un sous-réseau de cette carte ?
    pub fn on_link(&self, ip: Ipv4Addr) -> bool {
        self.ipv4.iter().any(|&(a, len)| {
            let mask = if len == 0 { 0 } else { u32::MAX << (32 - len.min(32)) };
            u32::from(a) & mask == u32::from(ip) & mask
        })
    }
}

#[cfg(windows)]
pub use imp::{adapters, sweep, npcap_available};

#[cfg(windows)]
mod imp {
    use super::*;
    use std::collections::HashSet;
    use std::ffi::{c_char, c_int, c_void, CStr, CString};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, OnceLock};
    use std::time::{Duration, Instant};

    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
        GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH};
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;

    const IF_TYPE_ETHERNET: u32 = 6;
    const IF_TYPE_WIFI: u32 = 71;
    const IF_OPER_UP: i32 = 1;

    pub fn adapters() -> Vec<Adapter> {
        let mut out = Vec::new();
        let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
        let mut size: u32 = 32 * 1024;
        let mut buf: Vec<u64>;
        unsafe {
            loop {
                buf = vec![0u64; size as usize / 8 + 1];
                let r = GetAdaptersAddresses(
                    AF_INET as u32,
                    flags,
                    std::ptr::null(),
                    buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH,
                    &mut size,
                );
                if r == 111 {
                    continue; // ERROR_BUFFER_OVERFLOW : `size` a été mis à jour
                }
                if r != 0 {
                    return out;
                }
                break;
            }
            let mut p = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
            while !p.is_null() {
                let a = &*p;
                p = a.Next;
                if a.OperStatus as i32 != IF_OPER_UP
                    || !(a.IfType == IF_TYPE_ETHERNET || a.IfType == IF_TYPE_WIFI)
                    || a.PhysicalAddressLength != 6
                {
                    continue;
                }
                let mut ipv4 = Vec::new();
                let mut u = a.FirstUnicastAddress;
                while !u.is_null() {
                    let ua = &*u;
                    u = ua.Next;
                    let sa = ua.Address.lpSockaddr;
                    if !sa.is_null() && (*sa).sa_family == AF_INET {
                        let sin = &*(sa as *const SOCKADDR_IN);
                        ipv4.push((Ipv4Addr::from(sin.sin_addr.S_un.S_addr.to_ne_bytes()), ua.OnLinkPrefixLength));
                    }
                }
                let guid = CStr::from_ptr(a.AdapterName as *const c_char).to_string_lossy().into_owned();
                let name = wide(a.FriendlyName);
                let mut mac = [0u8; 6];
                mac.copy_from_slice(&a.PhysicalAddress[..6]);
                out.push(Adapter {
                    guid,
                    name,
                    mac,
                    ipv4,
                    has_gateway: !a.FirstGatewayAddress.is_null(),
                    if_type: a.IfType,
                });
            }
        }
        out
    }

    unsafe fn wide(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }

    // --- wpcap.dll, chargée à l'exécution ---

    #[repr(C)]
    struct PcapPkthdr {
        ts_sec: i32,
        ts_usec: i32,
        caplen: u32,
        len: u32,
    }

    #[repr(C)]
    struct BpfProgram {
        bf_len: u32,
        bf_insns: *mut c_void,
    }

    type Pcap = *mut c_void;

    /// File d'envoi Npcap (`pcap_send_queue`) : les paquets sont envoyés par lots, en un
    /// seul appel au pilote. Sur une carte Wi-Fi, `pcap_sendpacket` bloque environ 3 ms par
    /// paquet ; par lots, le débit est limité par la carte et non plus par les appels.
    #[repr(C)]
    struct SendQueue {
        maxlen: u32,
        len: u32,
        buffer: *mut c_char,
    }

    struct QueueFns {
        alloc: unsafe extern "C" fn(u32) -> *mut SendQueue,
        destroy: unsafe extern "C" fn(*mut SendQueue),
        queue: unsafe extern "C" fn(*mut SendQueue, *const PcapPkthdr, *const u8) -> c_int,
        transmit: unsafe extern "C" fn(Pcap, *mut SendQueue, c_int) -> u32,
    }

    struct Wpcap {
        open_live: unsafe extern "C" fn(*const c_char, c_int, c_int, c_int, *mut c_char) -> Pcap,
        close: unsafe extern "C" fn(Pcap),
        sendpacket: unsafe extern "C" fn(Pcap, *const u8, c_int) -> c_int,
        next_ex: unsafe extern "C" fn(Pcap, *mut *mut PcapPkthdr, *mut *const u8) -> c_int,
        compile: unsafe extern "C" fn(Pcap, *mut BpfProgram, *const c_char, c_int, u32) -> c_int,
        setfilter: unsafe extern "C" fn(Pcap, *mut BpfProgram) -> c_int,
        freecode: unsafe extern "C" fn(*mut BpfProgram),
        geterr: unsafe extern "C" fn(Pcap) -> *const c_char,
        /// Absente des vieilles versions : on enverra alors paquet par paquet.
        sendqueue: Option<QueueFns>,
    }

    // Les pointeurs de fonction de la DLL sont valables pour toute la vie du processus.
    unsafe impl Send for Wpcap {}
    unsafe impl Sync for Wpcap {}

    fn load() -> Result<&'static Wpcap, String> {
        static LIB: OnceLock<Result<Wpcap, String>> = OnceLock::new();
        LIB.get_or_init(|| unsafe { load_inner() }).as_ref().map_err(Clone::clone)
    }

    unsafe fn load_inner() -> Result<Wpcap, String> {
        let missing = || {
            format!(
                "Npcap n'est pas installé. La recherche hors plage en a besoin pour envoyer des requêtes ARP. \
                 Installez-le depuis {NPCAP_URL} (gratuit), puis relancez la recherche."
            )
        };
        let mut sys = [0u16; 260];
        let n = GetSystemDirectoryW(sys.as_mut_ptr(), sys.len() as u32) as usize;
        if n == 0 || n >= sys.len() {
            return Err(missing());
        }
        let dir = String::from_utf16_lossy(&sys[..n]);
        // Npcap s'installe dans System32\Npcap ; en mode compatible WinPcap, dans System32.
        let mut module = std::ptr::null_mut();
        for path in [format!("{dir}\\Npcap\\wpcap.dll"), format!("{dir}\\wpcap.dll")] {
            let w: Vec<u16> = path.encode_utf16().chain([0]).collect();
            module = LoadLibraryExW(w.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH);
            if !module.is_null() {
                break;
            }
        }
        if module.is_null() {
            return Err(missing());
        }
        macro_rules! opt {
            ($name:literal) => {
                GetProcAddress(module, concat!($name, " ").as_ptr()).map(|f| std::mem::transmute(f))
            };
        }
        let sendqueue = (|| {
            Some(QueueFns {
                alloc: opt!("pcap_sendqueue_alloc")?,
                destroy: opt!("pcap_sendqueue_destroy")?,
                queue: opt!("pcap_sendqueue_queue")?,
                transmit: opt!("pcap_sendqueue_transmit")?,
            })
        })();
        macro_rules! sym {
            ($name:literal) => {{
                let f = GetProcAddress(module, concat!($name, "\0").as_ptr())
                    .ok_or_else(|| format!("wpcap.dll : fonction {} absente, Npcap trop ancien ?", $name))?;
                std::mem::transmute(f)
            }};
        }
        Ok(Wpcap {
            open_live: sym!("pcap_open_live"),
            close: sym!("pcap_close"),
            sendpacket: sym!("pcap_sendpacket"),
            next_ex: sym!("pcap_next_ex"),
            compile: sym!("pcap_compile"),
            setfilter: sym!("pcap_setfilter"),
            freecode: sym!("pcap_freecode"),
            geterr: sym!("pcap_geterr"),
            sendqueue,
        })
    }

    pub fn npcap_available() -> Result<(), String> {
        load().map(|_| ())
    }

    struct Handle {
        lib: &'static Wpcap,
        p: Pcap,
    }
    // Chaque handle n'est utilisé que par un seul thread à la fois.
    unsafe impl Send for Handle {}

    impl Handle {
        fn open(lib: &'static Wpcap, guid: &str, to_ms: i32) -> Result<Self, String> {
            let dev = CString::new(format!("\\Device\\NPF_{guid}")).unwrap();
            let mut err = [0 as c_char; 512];
            let p = unsafe { (lib.open_live)(dev.as_ptr(), 128, 0, to_ms, err.as_mut_ptr()) };
            if p.is_null() {
                let msg = unsafe { CStr::from_ptr(err.as_ptr()) }.to_string_lossy().into_owned();
                return Err(format!(
                    "Npcap ne peut pas ouvrir la carte ({msg}). Si Npcap a été installé avec l'option \
                     « réservé aux administrateurs », lancez Sonar en administrateur."
                ));
            }
            Ok(Handle { lib, p })
        }

        fn last_error(&self) -> String {
            unsafe { CStr::from_ptr((self.lib.geterr)(self.p)) }.to_string_lossy().into_owned()
        }

        fn filter(&self, expr: &str) -> Result<(), String> {
            let c = CString::new(expr).unwrap();
            let mut prog = BpfProgram { bf_len: 0, bf_insns: std::ptr::null_mut() };
            unsafe {
                if (self.lib.compile)(self.p, &mut prog, c.as_ptr(), 1, 0xffff_ffff) != 0 {
                    return Err(format!("filtre Npcap : {}", self.last_error()));
                }
                let r = (self.lib.setfilter)(self.p, &mut prog);
                (self.lib.freecode)(&mut prog);
                if r != 0 {
                    return Err(format!("filtre Npcap : {}", self.last_error()));
                }
            }
            Ok(())
        }
    }

    /// Plus gros lot envoyé en un appel : 256 trames de 60 octets, soit environ 20 Ko.
    const MAX_BATCH: usize = 256;

    struct Batch<'a> {
        f: &'a QueueFns,
        q: *mut SendQueue,
    }

    impl<'a> Batch<'a> {
        fn new(f: &'a QueueFns, packets: usize) -> Option<Self> {
            let size = packets * (std::mem::size_of::<PcapPkthdr>() + 60);
            let q = unsafe { (f.alloc)(size as u32) };
            (!q.is_null()).then_some(Batch { f, q })
        }

        /// Envoie les trames en un appel. Retourne le nombre de trames parties, ou `None`
        /// si la file ne fonctionne pas sur cette carte.
        fn send(&mut self, tx: &Handle, frames: &[[u8; 60]]) -> Option<u32> {
            unsafe {
                (*self.q).len = 0;
                let hdr = PcapPkthdr { ts_sec: 0, ts_usec: 0, caplen: 60, len: 60 };
                for f in frames {
                    if (self.f.queue)(self.q, &hdr, f.as_ptr()) != 0 {
                        return None;
                    }
                }
                let bytes = (self.f.transmit)(tx.p, self.q, 0) as usize;
                let per = std::mem::size_of::<PcapPkthdr>() + 60;
                if bytes == 0 {
                    return None;
                }
                Some((bytes / per).min(frames.len()) as u32)
            }
        }
    }

    impl Drop for Batch<'_> {
        fn drop(&mut self) {
            unsafe { (self.f.destroy)(self.q) }
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { (self.lib.close)(self.p) }
        }
    }

    /// Balaye `targets` sur la carte `adapter` à `pps` requêtes par seconde.
    /// `on_reply(ip, mac)` est appelé pour chaque nouvel appareil, `on_progress(envoyés, total)`
    /// régulièrement. Bloquant : à lancer dans un thread dédié.
    pub fn sweep(
        adapter: &Adapter,
        targets: &Targets,
        pps: u32,
        cancel: Arc<AtomicBool>,
        on_reply: impl Fn(Ipv4Addr, [u8; 6]) + Send + 'static,
        on_progress: impl Fn(u32, u32),
    ) -> Result<(), String> {
        let lib = load()?;
        let rx = Handle::open(lib, &adapter.guid, 50)?;
        rx.filter("arp and arp[6:2] = 2")?;
        let tx = Handle::open(lib, &adapter.guid, 50)?;

        // Une requête ARP dont l'IP source est la nôtre : la plupart des appareils y
        // répondent même s'ils sont dans une autre plage. Sans IPv4, on envoie une sonde
        // ARP (IP source 0.0.0.0, RFC 5227).
        let src_ip = adapter.ipv4.iter().map(|a| a.0).find(|ip| !ip.is_link_local()).or(adapter.ipv4.first().map(|a| a.0)).unwrap_or(Ipv4Addr::UNSPECIFIED);
        let own_mac = adapter.mac;
        let own_ips: HashSet<Ipv4Addr> = adapter.ipv4.iter().map(|a| a.0).collect();

        let stop = Arc::new(AtomicBool::new(false));
        let reader = {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let rx = rx;
                let mut seen: HashSet<(Ipv4Addr, [u8; 6])> = HashSet::new();
                let mut hdr: *mut PcapPkthdr = std::ptr::null_mut();
                let mut data: *const u8 = std::ptr::null();
                while !stop.load(Ordering::Relaxed) {
                    let r = unsafe { (rx.lib.next_ex)(rx.p, &mut hdr, &mut data) };
                    if r < 0 {
                        break;
                    }
                    if r == 0 || hdr.is_null() || data.is_null() {
                        continue; // délai écoulé sans paquet
                    }
                    let frame = unsafe { std::slice::from_raw_parts(data, (*hdr).caplen as usize) };
                    if let Some((ip, mac)) = parse_arp_reply(frame) {
                        if mac != own_mac && !own_ips.contains(&ip) && seen.insert((ip, mac)) {
                            on_reply(ip, mac);
                        }
                    }
                }
            })
        };

        let total = targets.len() as usize;
        let mut addresses = targets.iter();
        let pps = pps.clamp(100, 20_000) as f64;
        let start = Instant::now();
        let mut sent = 0u32;
        let mut send_err = None;
        let mut errors = 0u32;
        let mut batcher = tx.lib.sendqueue.as_ref().and_then(|f| Batch::new(f, MAX_BATCH));
        let mut i = 0usize;
        while i < total {
            if cancel.load(Ordering::Relaxed) || (errors > 50 && sent == 0) {
                break;
            }
            // Cadence : on envoie d'un coup tous les paquets dus à cet instant, puis on
            // dort si l'on est en avance. Un sleep Windows dure au moins 1 à 15 ms :
            // dormir avant chaque paquet plafonnerait le débit vers 200 paquets/s.
            let due = ((start.elapsed().as_secs_f64() * pps) as usize + 1).min(total);
            if due <= i {
                let ahead = Duration::from_secs_f64((i + 1) as f64 / pps).saturating_sub(start.elapsed());
                std::thread::sleep(ahead.clamp(Duration::from_millis(1), Duration::from_millis(20)));
                continue;
            }
            let end = due.min(i + MAX_BATCH);
            let frames: Vec<[u8; 60]> =
                addresses.by_ref().take(end - i).map(|t| build_arp_request(own_mac, src_ip, Ipv4Addr::from(t))).collect();
            let ok = loop {
                match batcher.as_mut() {
                    Some(b) => match b.send(&tx, &frames) {
                        Some(n) => break n,
                        // File refusée par le pilote : on repasse paquet par paquet.
                        None => batcher = None,
                    },
                    None => {
                        break frames
                            .iter()
                            .filter(|f| unsafe { (tx.lib.sendpacket)(tx.p, f.as_ptr(), f.len() as c_int) } == 0)
                            .count() as u32
                    }
                }
            };
            sent += ok;
            let failed = (frames.len() as u32).saturating_sub(ok);
            if failed > 0 {
                errors += failed;
                if send_err.is_none() {
                    send_err = Some(tx.last_error());
                }
            }
            if i / 512 != end / 512 {
                on_progress(end as u32, total as u32);
            }
            i = end;
        }
        drop(batcher);
        on_progress(total as u32, total as u32);
        // Les dernières réponses arrivent en quelques centaines de millisecondes.
        let tail = Instant::now();
        while tail.elapsed() < Duration::from_millis(1500) && !cancel.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(50));
        }
        stop.store(true, Ordering::Relaxed);
        let _ = reader.join();
        drop(tx);

        if sent == 0 && total > 0 && !cancel.load(Ordering::Relaxed) {
            return Err(format!(
                "{} : envoi Npcap refusé ({}).",
                adapter.name,
                send_err.unwrap_or_default()
            ));
        }
        Ok(())
    }
}

#[cfg(not(windows))]
pub fn adapters() -> Vec<Adapter> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn npcap_available() -> Result<(), String> {
    Err("Le balayage ARP hors plage n'existe que sous Windows.".into())
}

#[cfg(not(windows))]
pub fn sweep(
    _adapter: &Adapter,
    _targets: &Targets,
    _pps: u32,
    _cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    _on_reply: impl Fn(Ipv4Addr, [u8; 6]) + Send + 'static,
    _on_progress: impl Fn(u32, u32),
) -> Result<(), String> {
    npcap_available()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("10.0.0.0/16").unwrap(), Range { first: 0x0a00_0000, last: 0x0a00_ffff });
        assert_eq!(parse_range("10.0.3.7/24").unwrap().first, 0x0a00_0300);
        assert_eq!(parse_range("192.168.127.254").unwrap().len(), 1);
        assert_eq!(parse_range("10.1.0.1 - 10.1.0.10").unwrap().len(), 10);
        assert!(parse_range("10.0.0.0/4").is_err());
        assert!(parse_range("bonjour").is_err());
        assert!(parse_range("10.0.0.9-10.0.0.1").is_err());
        let defaults: Vec<String> = DEFAULT_RANGES.iter().map(|s| s.to_string()).collect();
        assert_eq!(parse_ranges(&defaults).unwrap().len(), 4);
        assert_eq!(parse_ranges(&defaults).unwrap().iter().map(Range::len).sum::<u64>(), 17_956_864);
        assert!(parse_ranges(&["10.0.0.0/8, 11.0.0.0/8".into()]).is_ok());
        assert!(parse_ranges(&["10.0.0.0/8, 11.0.0.0/8, 12.0.0.0/16".into()]).is_err());
        assert_eq!(parse_ranges(&["10.0.0.1, 10.0.0.2\n10.0.0.3".into()]).unwrap().len(), 3);
    }

    #[test]
    fn common_addresses_first() {
        let t: Vec<u32> = Targets::new(&[parse_range("10.0.0.0/23").unwrap()]).iter().collect();
        assert_eq!(t.len(), 512);
        assert_eq!(Ipv4Addr::from(t[0]), Ipv4Addr::new(10, 0, 0, 1));
        assert_eq!(Ipv4Addr::from(t[1]), Ipv4Addr::new(10, 0, 1, 1));
        assert_eq!(Ipv4Addr::from(t[2]), Ipv4Addr::new(10, 0, 0, 254));
        assert_eq!(Ipv4Addr::from(*t.last().unwrap()), Ipv4Addr::new(10, 0, 1, 255));
        // doublons fusionnés
        let merged = Targets::new(&[parse_range("10.0.0.0/24").unwrap(), parse_range("10.0.0.5").unwrap()]);
        assert_eq!(merged.len(), 256);
        assert_eq!(merged.iter().count(), 256);
    }

    #[test]
    fn whole_private_space_is_covered() {
        let defaults: Vec<String> = DEFAULT_RANGES.iter().map(|s| s.to_string()).collect();
        let t = Targets::new(&parse_ranges(&defaults).unwrap());
        assert_eq!(t.len(), 17_956_864);
        // Petites plages d'abord : le .1 de 169.254.0.0/16, puis celui de 192.168.0.0/16.
        let first: Vec<Ipv4Addr> = t.iter().take(65_537).map(Ipv4Addr::from).collect();
        assert_eq!(first[0], Ipv4Addr::new(169, 254, 0, 1));
        assert_eq!(first[256], Ipv4Addr::new(192, 168, 0, 1));
        // Tout est parcouru, un 10.x.x.x pris au hasard compris.
        let probe = u32::from(Ipv4Addr::new(10, 123, 45, 67));
        let (mut n, mut found) = (0u64, false);
        for ip in t.iter() {
            n += 1;
            found |= ip == probe;
        }
        assert_eq!(n, 17_956_864);
        assert!(found);
        // Plages qui se chevauchent : chaque adresse une seule fois.
        let overlap = Targets::new(&[parse_range("10.0.0.0/22").unwrap(), parse_range("10.0.1.0-10.0.5.9").unwrap()]);
        let all: Vec<u32> = overlap.iter().collect();
        let unique: std::collections::HashSet<u32> = all.iter().copied().collect();
        assert_eq!(all.len(), unique.len());
        assert_eq!(overlap.len(), 1024 + 256 + 10);
        assert_eq!(all.len() as u64, overlap.len());
        // Plage en bord d'espace : pas de débordement.
        assert_eq!(Targets::new(&[parse_range("255.255.255.0/24").unwrap()]).iter().count(), 256);
    }

    #[test]
    fn arp_frames() {
        let mac = [0x00, 0xe0, 0x4c, 0x36, 0x4b, 0x28];
        let f = build_arp_request(mac, Ipv4Addr::new(192, 168, 1, 13), Ipv4Addr::new(10, 0, 0, 50));
        assert_eq!(&f[0..6], &[0xff; 6]);
        assert_eq!(&f[12..14], &[0x08, 0x06]);
        assert_eq!(&f[20..22], &[0x00, 0x01]);
        assert_eq!(&f[38..42], &[10, 0, 0, 50]);
        assert!(parse_arp_reply(&f).is_none()); // une requête n'est pas une réponse

        let mut reply = f;
        reply[20..22].copy_from_slice(&[0x00, 0x02]);
        reply[22..28].copy_from_slice(&[0x00, 0x40, 0x9d, 0x01, 0x02, 0x03]);
        reply[28..32].copy_from_slice(&[10, 0, 0, 50]);
        let (ip, m) = parse_arp_reply(&reply).unwrap();
        assert_eq!(ip, Ipv4Addr::new(10, 0, 0, 50));
        assert_eq!(m[2], 0x9d);
    }

    #[test]
    fn on_link() {
        let a = Adapter {
            guid: String::new(),
            name: "Ethernet".into(),
            mac: [0; 6],
            ipv4: vec![(Ipv4Addr::new(192, 168, 1, 13), 24)],
            has_gateway: true,
            if_type: 6,
        };
        assert!(a.on_link(Ipv4Addr::new(192, 168, 1, 200)));
        assert!(!a.on_link(Ipv4Addr::new(192, 168, 127, 254)));
    }

    #[test]
    fn lists_adapters_without_panicking() {
        for a in adapters() {
            assert!(a.guid.starts_with('{'));
        }
    }
}
