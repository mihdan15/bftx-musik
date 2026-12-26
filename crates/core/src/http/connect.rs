//! Menyambung ke server: TCP ke salah satu alamatnya, lalu TLS.
//!
//! Keduanya tidak memakai bawaan ureq, karena di sebagian komputer sambungan
//! pertama ke tiap server bisa tertahan sampai gagal. Diukur 26 Desember 2026:
//!
//! - ureq mencoba alamat server satu per satu menurut urutan sistem, IPv6 dulu.
//!   Di jaringan yang punya alamat IPv6 tetapi jalurnya mati, batas waktunya
//!   habis sebelum giliran IPv4. [`Dialer`] mulai dari IPv4 dan mencoba alamat
//!   lain selagi menunggu.
//! - Pemeriksa sertifikat Windows mengunduh daftar pencabutan untuk tiap
//!   sertifikat yang belum pernah dilihatnya. Di komputer yang baru dipasangi
//!   aplikasi, semua sertifikat baru, dan di jaringan yang sama unduhan itu
//!   makan 5 detik per server. [`Tls`] memeriksa dengan daftar Mozilla di dalam
//!   program, dan baru bertanya ke Windows kalau sertifikatnya tidak dikenal.

use std::fmt;
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    ALL_VERSIONS, ClientConfig, ClientConnection, DigitallySignedStruct, RootCertStore, SignatureScheme, StreamOwned,
};
use ureq::Error;
use ureq::http::Uri;
use ureq::unversioned::transport::time;
use ureq::unversioned::transport::{
    Buffers, ConnectionDetails, Connector, Either, LazyBuffers, NextTimeout, ShutdownHandle, Transport,
    TransportAdapter,
};

/// Alamat berikutnya mulai dicoba kalau yang sebelumnya belum menjawab selama
/// ini. Percobaan yang sudah berjalan tetap ditunggu.
const NEXT_AFTER: Duration = Duration::from_millis(300);
/// Paling banyak alamat yang dicoba untuk satu sambungan.
const MAX_ATTEMPTS: usize = 8;
/// Batas menyambung kalau pemanggil tidak menyebutkannya.
const LONGEST: Duration = Duration::from_secs(10);

/// Membuka sambungan TCP ke alamat pertama yang menjawab.
#[derive(Debug, Default)]
pub struct Dialer {
    /// IPv6 yang dicoba lebih dulu. Menyala setelah IPv4 kalah di sambungan
    /// terakhir, dan padam lagi setelah IPv6 yang kalah.
    ipv6_first: AtomicBool,
}

impl<In: Transport> Connector<In> for Dialer {
    type Out = Either<In, Socket>;

    fn connect(&self, details: &ConnectionDetails, chained: Option<In>) -> Result<Option<Self::Out>, Error> {
        // Sudah tersambung lewat proksi.
        if let Some(transport) = chained {
            return Ok(Some(Either::A(transport)));
        }

        let bound = bound_to_ipv6(details.uri);
        let ipv6_first = bound.unwrap_or_else(|| self.ipv6_first.load(Ordering::Relaxed));
        let limit = match details.timeout.after {
            time::Duration::Exact(limit) => limit,
            time::Duration::NotHappening => LONGEST,
        };
        let connect = |addr: SocketAddr, limit| TcpStream::connect_timeout(&addr, limit);
        let (addr, stream) =
            dial(ordered(&details.addrs, ipv6_first), limit, connect).map_err(|err| late(err, &details.timeout))?;

        let both = details.addrs.iter().any(SocketAddr::is_ipv6) && details.addrs.iter().any(SocketAddr::is_ipv4);
        if both && bound.is_none() {
            self.ipv6_first.store(addr.is_ipv6(), Ordering::Relaxed);
        }

        stream.set_nodelay(true)?;
        let config = details.config;
        let socket = Socket {
            stream: Arc::new(stream),
            buffers: LazyBuffers::new(config.input_buffer_size(), config.output_buffer_size()),
            read_limit: None,
            write_limit: None,
        };
        (details.register_shutdown)(Arc::downgrade(&socket.stream) as Weak<dyn ShutdownHandle>)?;
        Ok(Some(Either::B(socket)))
    }
}

/// Alamat audio YouTube hanya dilayani untuk alamat IP yang memintanya, dan
/// alamat IP itu tertulis di dalamnya. `Some(true)` kalau yang tertulis IPv6,
/// jadi berkasnya juga harus diambil lewat IPv6.
fn bound_to_ipv6(uri: &Uri) -> Option<bool> {
    if !uri.host()?.ends_with(".googlevideo.com") {
        return None;
    }
    let text = uri.path_and_query()?.as_str();
    let (_, rest) = ["?ip=", "&ip=", "/ip/"].iter().find_map(|mark| text.split_once(mark))?;
    let ip = rest.split(['&', '/']).next()?;
    Some(ip.contains(':') || ip.contains("%3A") || ip.contains("%3a"))
}

/// Urutan alamat yang dicoba: dua dari keluarga yang diutamakan, lalu
/// bergantian dengan keluarga yang lain.
fn ordered(addrs: &[SocketAddr], ipv6_first: bool) -> Vec<SocketAddr> {
    let (first, second): (Vec<_>, Vec<_>) = addrs.iter().partition(|addr| addr.is_ipv6() == ipv6_first);
    let mut first = first.into_iter();
    let mut second = second.into_iter();
    let mut order: Vec<SocketAddr> = first.next().into_iter().collect();
    while order.len() < addrs.len() {
        order.extend(first.next());
        order.extend(second.next());
    }
    order.truncate(MAX_ATTEMPTS);
    order
}

/// Menyambung ke alamat pertama yang menjawab. Alamat berikutnya mulai dicoba
/// begitu yang sebelumnya gagal, atau belum menjawab selama [`NEXT_AFTER`].
/// Sambungan yang kalah cepat ditutup begitu jadi.
fn dial<S: Send + 'static>(
    addrs: Vec<SocketAddr>,
    limit: Duration,
    connect: impl Fn(SocketAddr, Duration) -> io::Result<S> + Clone + Send + 'static,
) -> io::Result<(SocketAddr, S)> {
    let deadline = Instant::now() + limit;
    let (answer, answers) = mpsc::channel();
    let mut waiting = addrs.into_iter();
    let mut running = 0usize;
    let mut failure = None;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        if let Some(addr) = waiting.next() {
            let (answer, connect) = (answer.clone(), connect.clone());
            thread::Builder::new().name("bftx-musik-sambung".to_owned()).spawn(move || {
                let _ = answer.send((addr, connect(addr, left)));
            })?;
            running += 1;
        }
        if running == 0 {
            return Err(failure.unwrap_or_else(|| io::ErrorKind::AddrNotAvailable.into()));
        }
        let wait = if waiting.len() == 0 { left } else { left.min(NEXT_AFTER) };
        // Galat di sini hanya berarti belum ada jawaban.
        if let Ok((addr, outcome)) = answers.recv_timeout(wait) {
            match outcome {
                Ok(stream) => return Ok((addr, stream)),
                Err(err) => failure = Some(err),
            }
            running -= 1;
        }
    }
}

/// Sambungan TCP.
pub struct Socket {
    /// Dibagi dengan ureq, yang menutupnya kalau kliennya dimatikan.
    stream: Arc<TcpStream>,
    buffers: LazyBuffers,
    /// Batas waktu yang terakhir dipasang di soketnya.
    read_limit: Option<Duration>,
    write_limit: Option<Duration>,
}

impl fmt::Debug for Socket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Socket").finish_non_exhaustive()
    }
}

impl Transport for Socket {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), Error> {
        let timeout = timeout.for_write();
        let limit = remaining(&timeout)?;
        if limit != self.write_limit {
            self.stream.set_write_timeout(limit)?;
            self.write_limit = limit;
        }
        (&*self.stream).write_all(&self.buffers.output()[..amount]).map_err(|err| late(err, &timeout))
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, Error> {
        let timeout = timeout.for_read();
        let limit = remaining(&timeout)?;
        if limit != self.read_limit {
            self.stream.set_read_timeout(limit)?;
            self.read_limit = limit;
        }
        let input = self.buffers.input_append_buf();
        let amount = loop {
            match (&*self.stream).read(input) {
                Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                outcome => break outcome.map_err(|err| late(err, &timeout))?,
            }
        };
        self.buffers.input_appended(amount);
        Ok(amount > 0)
    }

    /// Sambungan yang menganggur masih terbuka kalau tidak ada yang bisa
    /// dibaca darinya. Yang sudah ditutup server langsung terbaca habis.
    fn is_open(&mut self) -> bool {
        let quiet = self.stream.set_nonblocking(true).is_ok()
            && matches!((&*self.stream).read(&mut [0]), Err(err) if err.kind() == io::ErrorKind::WouldBlock);
        quiet && self.stream.set_nonblocking(false).is_ok()
    }
}

/// Batas waktu untuk soket. Batas yang sudah lewat menjadi galat, karena soket
/// tidak menerima batas nol.
fn remaining(timeout: &NextTimeout) -> Result<Option<Duration>, Error> {
    match timeout.after {
        time::Duration::Exact(Duration::ZERO) => Err(Error::Timeout(timeout.reason)),
        time::Duration::Exact(left) => Ok(Some(left)),
        time::Duration::NotHappening => Ok(None),
    }
}

/// Galat soket dalam bentuk ureq. Windows melaporkan batas waktu yang lewat
/// sebagai `TimedOut`, sistem lain sebagai `WouldBlock`.
fn late(err: io::Error, timeout: &NextTimeout) -> Error {
    match err.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Error::Timeout(timeout.reason),
        _ => Error::Io(err),
    }
}

/// Membungkus sambungan TCP dengan TLS.
#[derive(Debug)]
pub struct Tls {
    config: Arc<ClientConfig>,
}

impl Tls {
    pub fn new(crypto: Arc<CryptoProvider>) -> Tls {
        let config = ClientConfig::builder_with_provider(Arc::clone(&crypto))
            .with_protocol_versions(ALL_VERSIONS)
            .expect("penyedia kripto mendukung TLS 1.2 dan 1.3")
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Verifier::new(crypto)))
            .with_no_client_auth();
        Tls { config: Arc::new(config) }
    }
}

impl<In: Transport> Connector<In> for Tls {
    type Out = Either<In, Secured>;

    fn connect(&self, details: &ConnectionDetails, chained: Option<In>) -> Result<Option<Self::Out>, Error> {
        let Some(transport) = chained else { return Ok(None) };
        if !details.needs_tls() || transport.is_tls() {
            return Ok(Some(Either::A(transport)));
        }

        let host = details.uri.host().unwrap_or_default().trim_start_matches('[').trim_end_matches(']');
        let name = ServerName::try_from(host.to_owned()).map_err(|_| Error::HostNotFound)?;
        let mut conn = ClientConnection::new(Arc::clone(&self.config), name)?;
        let mut sock = TransportAdapter::new(transport.boxed(), Arc::clone(&details.current_time));
        sock.set_timeout(after_dialing(details)?);
        conn.complete_io(&mut sock)?;

        let config = details.config;
        let buffers = LazyBuffers::new(config.input_buffer_size(), config.output_buffer_size());
        Ok(Some(Either::B(Secured { buffers, stream: StreamOwned::new(conn, sock) })))
    }
}

/// Sisa batas menyambung setelah sambungan TCP-nya jadi.
fn after_dialing(details: &ConnectionDetails) -> Result<NextTimeout, Error> {
    let mut timeout = details.timeout;
    if let (time::Duration::Exact(limit), time::Instant::Exact(start), time::Instant::Exact(now)) =
        (timeout.after, details.now, (details.current_time)())
    {
        timeout.after = time::Duration::Exact(limit.saturating_sub(now.saturating_duration_since(start)));
    }
    remaining(&timeout)?;
    Ok(timeout)
}

/// Sambungan yang sudah terenkripsi.
pub struct Secured {
    buffers: LazyBuffers,
    stream: StreamOwned<ClientConnection, TransportAdapter>,
}

impl fmt::Debug for Secured {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Secured").finish_non_exhaustive()
    }
}

impl Transport for Secured {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), Error> {
        self.stream.sock.set_timeout(timeout);
        self.stream.write_all(&self.buffers.output()[..amount])?;
        Ok(())
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, Error> {
        self.stream.sock.set_timeout(timeout);
        let amount = self.stream.read(self.buffers.input_append_buf())?;
        self.buffers.input_appended(amount);
        Ok(amount > 0)
    }

    fn is_open(&mut self) -> bool {
        self.stream.sock.get_mut().is_open()
    }

    fn is_tls(&self) -> bool {
        true
    }
}

/// Pemeriksa sertifikat server.
///
/// Daftar Mozilla yang ikut di program dicoba lebih dulu, karena tidak butuh
/// jaringan. Sertifikat yang tidak dikenalnya diperiksa sistem operasi. Itu
/// yang terjadi di komputer yang antivirusnya memeriksa lalu lintas HTTPS:
/// sertifikatnya dibuat antivirus itu, dan hanya Windows yang mengenalnya.
#[derive(Debug)]
struct Verifier {
    mozilla: Arc<WebPkiServerVerifier>,
    #[cfg(not(target_os = "android"))]
    system: Option<rustls_platform_verifier::Verifier>,
}

impl Verifier {
    fn new(crypto: Arc<CryptoProvider>) -> Verifier {
        let roots = RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
        let mozilla = WebPkiServerVerifier::builder_with_provider(Arc::new(roots), Arc::clone(&crypto))
            .build()
            .expect("daftar sertifikat Mozilla tidak kosong");
        Verifier {
            mozilla,
            #[cfg(not(target_os = "android"))]
            system: rustls_platform_verifier::Verifier::new(crypto).ok(),
        }
    }
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let known = self.mozilla.verify_server_cert(end_entity, intermediates, server_name, ocsp_response, now);
        #[cfg(not(target_os = "android"))]
        if known.is_err()
            && let Some(system) = &self.system
        {
            return system.verify_server_cert(end_entity, intermediates, server_name, ocsp_response, now);
        }
        known
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.mozilla.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.mozilla.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.mozilla.supported_verify_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v4(last: u8) -> SocketAddr {
        SocketAddr::from(([192, 0, 2, last], 443))
    }

    fn v6(last: u16) -> SocketAddr {
        SocketAddr::from(([0x2001, 0xdb8, 0, 0, 0, 0, 0, last], 443))
    }

    #[test]
    fn preferred_family_goes_first() {
        let addrs = [v6(1), v6(2), v6(3), v4(1), v4(2), v4(3)];
        assert_eq!(ordered(&addrs, false), [v4(1), v4(2), v6(1), v4(3), v6(2), v6(3)]);
        assert_eq!(ordered(&addrs, true), [v6(1), v6(2), v4(1), v6(3), v4(2), v4(3)]);
        // Hanya satu keluarga, atau tidak ada sama sekali.
        assert_eq!(ordered(&addrs[..3], false), [v6(1), v6(2), v6(3)]);
        assert_eq!(ordered(&[v4(9)], true), [v4(9)]);
        assert_eq!(ordered(&[], false), []);
        let many: Vec<_> = (0..20).map(v4).collect();
        assert_eq!(ordered(&many, false).len(), MAX_ATTEMPTS);
    }

    /// Alamat `192.0.2.x` dan IPv6 di sini tidak menjawab sampai batasnya,
    /// kecuali yang disebut.
    fn dead_except(alive: SocketAddr) -> impl Fn(SocketAddr, Duration) -> io::Result<&'static str> + Clone + Send {
        move |addr, limit| {
            if addr == alive {
                return Ok("tersambung");
            }
            thread::sleep(limit);
            Err(io::ErrorKind::TimedOut.into())
        }
    }

    #[test]
    fn dead_addresses_are_not_waited_for() {
        let start = Instant::now();
        let order = ordered(&[v6(1), v6(2), v4(1)], true);
        let (addr, answer) = dial(order, Duration::from_secs(5), dead_except(v4(1))).unwrap();
        assert_eq!((addr, answer), (v4(1), "tersambung"));
        let took = start.elapsed();
        assert!(took >= NEXT_AFTER * 2 && took < Duration::from_secs(2), "makan {took:?}");
    }

    #[test]
    fn refused_addresses_are_skipped_at_once() {
        let start = Instant::now();
        let connect = |addr: SocketAddr, _| match addr {
            SocketAddr::V4(_) => Err(io::ErrorKind::NetworkUnreachable.into()),
            SocketAddr::V6(_) => Ok(()),
        };
        let (addr, ()) = dial(vec![v4(1), v4(2), v6(1)], Duration::from_secs(5), connect).unwrap();
        assert_eq!(addr, v6(1));
        assert!(start.elapsed() < NEXT_AFTER, "makan {:?}", start.elapsed());
    }

    #[test]
    fn gives_up_at_the_limit() {
        let start = Instant::now();
        let err = dial(vec![v4(1), v4(2)], Duration::from_millis(700), dead_except(v6(1))).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(2));

        let refuse = |_, _| Err::<(), _>(io::ErrorKind::ConnectionRefused.into());
        let err = dial(vec![v4(1), v4(2)], Duration::from_secs(5), refuse).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::ConnectionRefused);
        assert!(dial(Vec::new(), Duration::from_secs(5), refuse).is_err());
    }

    #[test]
    fn audio_addresses_name_their_family() {
        let bound = |uri: &str| bound_to_ipv6(&uri.parse().unwrap());
        assert_eq!(bound("https://rr1---sn-x.googlevideo.com/videoplayback?ip=192.0.2.7&itag=140"), Some(false));
        assert_eq!(bound("https://rr1---sn-x.googlevideo.com/videoplayback?a=1&ip=2001%3Adb8%3A%3A1&b=2"), Some(true));
        assert_eq!(bound("https://manifest.googlevideo.com/api/manifest/ip/2001:db8::1/id/x"), Some(true));
        assert_eq!(bound("https://manifest.googlevideo.com/api/manifest/ip/192.0.2.7/id/x"), Some(false));
        assert_eq!(bound("https://rr1---sn-x.googlevideo.com/videoplayback?itag=140"), None);
        assert_eq!(bound("https://contoh.test/?ip=2001%3Adb8%3A%3A1"), None);
    }
}
