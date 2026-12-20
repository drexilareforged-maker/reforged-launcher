// Our server's API (server/src/api.rs), over HTTPS with the server's own certificate pinned by its SHA-256: no
// certificate authority or domain name is needed, and no other server can stand in for ours. Plain HTTP is taken only
// for a server on this PC (tests).
// (launcher 0.18.3) Also a public route (`Api::public`: the project's website and GitHub, checked against the public
// certificate authorities, through the system's proxy when one is set), and errors that name what failed: a connection
// that can't be made comes back as "RF-NNN|detail" (RF-201 no name lookup, RF-202 out of reach, RF-203 a certificate
// other than ours or a public one: the connection is intercepted, RF-204 another secure-connection failure, RF-205 the
// server busy), so the launcher's page never guesses from the words. See launcher/ui/errors.js for the codes.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
pub struct Api {
    base: String,
    agent: ureq::Agent,
}

#[derive(Debug)]
struct Pinned {
    sha256: Vec<u8>,
    provider: Arc<rustls::crypto::CryptoProvider>,
}

/// What a pinned connection refuses with: the words the launcher reads as RF-203 (an interception)
pub const PIN_DIFFERS: &str = "this isn't the game server this launcher knows (its certificate differs)";

impl rustls::client::danger::ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        end_entity: &rustls::pki_types::CertificateDer<'_>,
        _intermediates: &[rustls::pki_types::CertificateDer<'_>],
        _name: &rustls::pki_types::ServerName<'_>,
        _ocsp: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        if Sha256::digest(end_entity.as_ref()).as_slice() == self.sha256.as_slice() {
            Ok(rustls::client::danger::ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General(PIN_DIFFERS.into()))
        }
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

pub fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

fn local(base: &str) -> bool {
    ["http://127.0.0.1", "http://localhost"].iter().any(|p| base.starts_with(p))
}

// --- what went wrong, as a code ---

/// "RF-NNN|detail"
pub fn coded(code: &str, detail: impl std::fmt::Display) -> String {
    format!("{}|{}", code, detail)
}

/// The code at the start of an error ("RF-202" of "RF-202|..."), if it has one
pub fn code_of(e: &str) -> Option<&str> {
    let (c, _) = e.split_once('|')?;
    (c.len() == 6 && c.starts_with("RF-") && c[3..].bytes().all(|b| b.is_ascii_digit())).then_some(c)
}

/// A connection's failure as a code and the words of it. RF-203 when the certificate offered isn't ours (the pin) or
/// isn't one a public authority vouches for: something between this PC and the server opens the connection (an
/// antivirus' HTTPS scanning, a proxy, a filtering network); RF-204 another TLS failure (a wrong clock among them);
/// RF-202 a connection refused, reset (as some networks do to block an address) or timed out; RF-201 no name lookup.
pub fn transport_code(t: &ureq::Transport) -> &'static str {
    use std::error::Error;
    let mut src: Option<&(dyn Error + 'static)> = t.source();
    let mut io_kind = None;
    while let Some(e) = src {
        if let Some(r) = e.downcast_ref::<rustls::Error>() {
            return tls_code(r);
        }
        if let Some(io) = e.downcast_ref::<std::io::Error>() {
            io_kind.get_or_insert(io.kind());
            if let Some(r) = io.get_ref().and_then(|x| x.downcast_ref::<rustls::Error>()) {
                return tls_code(r);
            }
        }
        src = e.source();
    }
    match t.kind() {
        ureq::ErrorKind::Dns => "RF-201",
        ureq::ErrorKind::ConnectionFailed | ureq::ErrorKind::Io | ureq::ErrorKind::ProxyConnect | ureq::ErrorKind::ProxyUnauthorized
        | ureq::ErrorKind::InvalidProxyUrl => "RF-202",
        // (an answer that isn't HTTP, or redirects in a circle: a filtering network's own page, often)
        ureq::ErrorKind::BadStatus | ureq::ErrorKind::BadHeader | ureq::ErrorKind::TooManyRedirects => "RF-204",
        _ => if io_kind.is_some() { "RF-202" } else { "RF-900" },
    }
}

/// (lobby8) Whether a failed call may be tried again: its connection failed (a name lookup, a reset or cut connection, a
/// TLS failure that is not the certificate, a server busy: RF-201, 202, 204, 205). The certificate (RF-203) and the
/// server's own refusals (no code) are not.
pub fn retryable(e: &str) -> bool {
    matches!(code_of(e), Some("RF-201") | Some("RF-202") | Some("RF-204") | Some("RF-205"))
}

fn tls_code(e: &rustls::Error) -> &'static str {
    use rustls::CertificateError as C;
    match e {
        rustls::Error::General(s) if s == PIN_DIFFERS => "RF-203",
        rustls::Error::InvalidCertificate(c) => match c {
            C::Expired | C::NotValidYet | C::ExpiredContext { .. } | C::NotValidYetContext { .. } => "RF-204",
            _ => "RF-203",
        },
        _ => "RF-204",
    }
}

/// A failed request in the launcher's words: "RF-NNN|..." for a connection that failed or a server that is down or
/// busy (5xx); the server's own reason, uncoded, for anything else it refused (4xx), as before.
pub fn fail_text(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, r) => {
            let v: Value = r.into_json().unwrap_or(Value::Null);
            let said = v["error"].as_str().map(str::to_string).unwrap_or_else(|| format!("the server answered {}", code));
            if code >= 500 { coded("RF-205", format!("{} ({})", said, code)) } else { said }
        }
        ureq::Error::Transport(t) => {
            let code = transport_code(&t);
            coded(code, format!("the server can't be reached: {}", t))
        }
    }
}

/// A file write that failed: a full disk (RF-303), or a folder the launcher may not write in (RF-304: permissions,
/// Windows' Controlled folder access, an antivirus)
pub fn write_code(e: &std::io::Error) -> &'static str {
    match e.raw_os_error() {
        Some(112) | Some(39) => "RF-303",
        _ if e.kind() == std::io::ErrorKind::StorageFull => "RF-303",
        _ => "RF-304",
    }
}

// --- the certificate a connection is offered (the report's and an interception's: whose it is) ---

#[derive(Debug)]
struct Grab {
    seen: Mutex<Option<Vec<u8>>>,
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl rustls::client::danger::ServerCertVerifier for Grab {
    fn verify_server_cert(
        &self,
        end_entity: &rustls::pki_types::CertificateDer<'_>,
        _intermediates: &[rustls::pki_types::CertificateDer<'_>],
        _name: &rustls::pki_types::ServerName<'_>,
        _ocsp: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        *self.seen.lock().unwrap() = Some(end_entity.as_ref().to_vec());
        // (only looked at: the connection goes no further, nothing is sent over it)
        Err(rustls::Error::General("looked at".into()))
    }
    fn verify_tls12_signature(&self, m: &[u8], c: &rustls::pki_types::CertificateDer<'_>, d: &rustls::DigitallySignedStruct)
        -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(m, c, d, &self.provider.signature_verification_algorithms)
    }
    fn verify_tls13_signature(&self, m: &[u8], c: &rustls::pki_types::CertificateDer<'_>, d: &rustls::DigitallySignedStruct)
        -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(m, c, d, &self.provider.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

/// The certificate a TLS server at host:port offers this PC (or what stands in its way): its SHA-256 and the names
/// in it. The handshake stops once it has been seen.
#[derive(Clone, Debug, PartialEq)]
pub struct CertSeen {
    pub sha256: String,
    pub issuer: String,
    pub subject: String,
}

pub fn peek_cert(host: &str, port: u16, timeout: Duration) -> Result<CertSeen, String> {
    use std::net::{TcpStream, ToSocketAddrs};
    let addr = (host, port).to_socket_addrs().map_err(|e| coded("RF-201", e))?.next().ok_or_else(|| coded("RF-201", "no address"))?;
    let mut tcp = TcpStream::connect_timeout(&addr, timeout).map_err(|e| coded("RF-202", e))?;
    let _ = tcp.set_read_timeout(Some(timeout));
    let _ = tcp.set_write_timeout(Some(timeout));
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let grab = Arc::new(Grab { seen: Mutex::new(None), provider: provider.clone() });
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .dangerous()
        .with_custom_certificate_verifier(grab.clone())
        .with_no_client_auth();
    let name = rustls::pki_types::ServerName::try_from(host.to_string()).map_err(|e| e.to_string())?;
    let mut conn = rustls::ClientConnection::new(Arc::new(config), name).map_err(|e| e.to_string())?;
    let res = conn.complete_io(&mut tcp);
    let der = grab.seen.lock().unwrap().take();
    match der {
        Some(der) => Ok(CertSeen { sha256: hex(&Sha256::digest(&der)), issuer: cert_name(&der, 3).unwrap_or_default(), subject: cert_name(&der, 5).unwrap_or_default() }),
        None => Err(match res {
            Err(e) if matches!(e.kind(), std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted | std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock | std::io::ErrorKind::UnexpectedEof) => coded("RF-202", format!("the connection was cut before a certificate came: {}", e)),
            Err(e) => coded("RF-204", e),
            Ok(_) => coded("RF-204", "no certificate came"),
        }),
    }
}

// A DER item at `i`: (tag, start of its content, its length)
fn der_at(d: &[u8], i: usize) -> Option<(u8, usize, usize)> {
    let tag = *d.get(i)?;
    let first = *d.get(i + 1)? as usize;
    let (len, start) = if first < 0x80 {
        (first, i + 2)
    } else {
        let n = first & 0x7f;
        if n == 0 || n > 4 {
            return None;
        }
        let mut len = 0usize;
        for k in 0..n {
            len = (len << 8) | *d.get(i + 2 + k)? as usize;
        }
        (len, i + 2 + n)
    };
    (start + len <= d.len()).then_some((tag, start, len))
}

// The items inside a constructed DER item's content
fn der_children(d: &[u8], start: usize, len: usize) -> Vec<(u8, usize, usize)> {
    let mut out = Vec::new();
    let mut i = start;
    while i < start + len {
        let Some((t, s, l)) = der_at(d, i) else { break };
        out.push((t, s, l));
        i = s + l;
    }
    out
}

fn der_text(d: &[u8], tag: u8, s: usize, l: usize) -> String {
    let b = &d[s..s + l];
    match tag {
        0x1e => String::from_utf16_lossy(&b.chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        0x14 => b.iter().map(|&c| c as char).collect(),
        _ => String::from_utf8_lossy(b).into_owned(),
    }
}

/// A certificate's issuer (`which` 3: the tbsCertificate's fourth item) or subject (5), as "CN" (else "O") text
pub fn cert_name(der: &[u8], which: usize) -> Option<String> {
    let (_, s, l) = der_at(der, 0)?;
    let (_, ts, tl) = *der_children(der, s, l).first()?;
    let mut tbs = der_children(der, ts, tl);
    if tbs.first().map(|x| x.0) != Some(0xa0) {
        tbs.insert(0, (0xa0, 0, 0)); // (version 1: no [0] version item)
    }
    let (_, ns, nl) = *tbs.get(which)?;
    let (mut cn, mut o) = (None, None);
    for (_, rs, rl) in der_children(der, ns, nl) {
        for (_, as_, al) in der_children(der, rs, rl) {
            let parts = der_children(der, as_, al);
            if parts.len() < 2 || parts[0].0 != 0x06 {
                continue;
            }
            let oid = &der[parts[0].1..parts[0].1 + parts[0].2];
            let text = der_text(der, parts[1].0, parts[1].1, parts[1].2);
            if oid == [0x55, 0x04, 0x03] && cn.is_none() {
                cn = Some(text);
            } else if oid == [0x55, 0x04, 0x0a] && o.is_none() {
                o = Some(text);
            }
        }
    }
    cn.or(o)
}

/// An HTTP Date header ("Wed, 10 Dec 2026 13:45:02 GMT") as seconds since 1970
pub fn http_date(s: &str) -> Option<i64> {
    let p: Vec<&str> = s.split_whitespace().collect();
    if p.len() < 5 {
        return None;
    }
    let day: i64 = p[1].parse().ok()?;
    let month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].iter().position(|m| m.eq_ignore_ascii_case(p[2]))? as i64 + 1;
    let year: i64 = p[3].parse().ok()?;
    let t: Vec<i64> = p[4].split(':').map(|x| x.parse().ok()).collect::<Option<Vec<_>>>()?;
    if t.len() != 3 {
        return None;
    }
    // (days from the civil date: Howard Hinnant's algorithm)
    let (y, m) = if month <= 2 { (year - 1, month + 9) } else { (year, month - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + t[0] * 3600 + t[1] * 60 + t[2])
}

/// The proxy Windows' own settings name for web pages (WinINET, Internet Options), "http://host:port", when one is set
/// and it is an HTTP one; read from the registry value given (tests give their own)
pub fn proxy_from(enabled: bool, server: &str) -> Option<String> {
    if !enabled {
        return None;
    }
    let server = server.trim();
    // "host:port", or per protocol: "http=host:port;https=host:port;socks=..."
    let pick = if server.contains('=') {
        server.split(';').filter_map(|p| p.split_once('=')).find(|(k, _)| k.eq_ignore_ascii_case("https")).or_else(|| server.split(';').filter_map(|p| p.split_once('=')).find(|(k, _)| k.eq_ignore_ascii_case("http"))).map(|(_, v)| v.trim().to_string())?
    } else {
        server.to_string()
    };
    if pick.is_empty() || pick.starts_with("socks") {
        return None;
    }
    Some(if pick.contains("://") { pick } else { format!("http://{}", pick) })
}

/// What a probe got: an HTTP status (any) and the answer's Date header
pub struct Probe {
    pub status: u16,
    pub date: Option<String>,
    pub location: Option<String>,
}

impl Api {
    /// `base` as "https://host:port" (or "http://127.0.0.1:port" for a server on this PC); `pin` the server
    /// certificate's SHA-256 in hex.
    pub fn new(base: &str, pin: &str) -> Result<Api, String> {
        Self::with(base, pin, Duration::from_secs(10), Duration::from_secs(45))
    }

    /// The same, with its own timeouts (the report's tests: 5 s each)
    pub fn with(base: &str, pin: &str, connect: Duration, read: Duration) -> Result<Api, String> {
        let base = base.trim().trim_end_matches('/').to_string();
        let mut b = ureq::AgentBuilder::new().timeout_connect(connect).timeout_read(read).timeout_write(Duration::from_secs(60));
        if base.starts_with("https://") {
            let sha256 = unhex(pin).filter(|p| p.len() == 32).ok_or("the server's certificate fingerprint is missing or not 64 hex digits")?;
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            let config = rustls::ClientConfig::builder_with_provider(provider.clone())
                .with_safe_default_protocol_versions()
                .map_err(|e| e.to_string())?
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(Pinned { sha256, provider }))
                .with_no_client_auth();
            b = b.tls_config(Arc::new(config));
        } else if !local(&base) {
            return Err("the server must be reached over HTTPS".into());
        }
        Ok(Api { base, agent: b.build() })
    }

    /// (launcher 0.18.3) A public route: `base` "https://..." checked against the public certificate authorities (as a
    /// browser does), through `proxy` ("http://host:port", the system's) when one is given. Plain HTTP only on this PC.
    pub fn public(base: &str, proxy: Option<&str>, connect: Duration, read: Duration) -> Result<Api, String> {
        let base = base.trim().trim_end_matches('/').to_string();
        if !base.starts_with("https://") && !local(&base) {
            return Err("a public route must be HTTPS".into());
        }
        let mut b = ureq::AgentBuilder::new().timeout_connect(connect).timeout_read(read).timeout_write(Duration::from_secs(60));
        if let Some(p) = proxy.filter(|_| !local(&base)) {
            if let Ok(p) = ureq::Proxy::new(p) {
                b = b.proxy(p);
            }
        }
        Ok(Api { base, agent: b.build() })
    }

    /// The same agent, not following redirects (the report's hops)
    pub fn no_redirects(&self, proxy: Option<&str>, timeout: Duration) -> Api {
        let mut b = ureq::AgentBuilder::new().timeout_connect(timeout).timeout_read(timeout).redirects(0);
        if let Some(p) = proxy.and_then(|p| ureq::Proxy::new(p).ok()) {
            b = b.proxy(p);
        }
        Api { base: self.base.clone(), agent: b.build() }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    /// The server's host, as the relay is reached at it.
    pub fn host(&self) -> String {
        let rest = self.base.split("://").nth(1).unwrap_or("");
        let hostport = rest.split('/').next().unwrap_or("");
        match hostport.rfind(':') {
            Some(i) if !hostport.starts_with('[') => hostport[..i].to_string(),
            _ => hostport.to_string(),
        }
    }

    fn request(&self, method: &str, path: &str, token: Option<&str>) -> ureq::Request {
        let r = self.agent.request(method, &format!("{}{}", self.base, path));
        match token {
            Some(t) => r.set("Authorization", &format!("Bearer {}", t)),
            None => r,
        }
    }

    fn answer(res: Result<ureq::Response, ureq::Error>) -> Result<Value, String> {
        match res {
            Ok(r) => r.into_json::<Value>().map_err(|e| format!("the server's answer: {}", e)),
            Err(e) => Err(fail_text(e)),
        }
    }

    /// A JSON call: Ok(the answer), Err(the server's own reason, or why it couldn't be reached).
    pub fn call(&self, method: &str, path: &str, token: Option<&str>, body: Option<&Value>) -> Result<Value, String> {
        let r = self.request(method, path, token);
        Self::answer(match body {
            Some(b) => r.send_json(b.clone()),
            None => r.call(),
        })
    }

    /// (lobby8) A JSON call that is tried again while the CONNECTION fails: a TLS handshake cut ("tls connection init
    /// failed: unexpected end of file", players' report 17.12), a reset, a time-out, a server busy for a moment (RF-201,
    /// RF-202, RF-204, RF-205). `waits` is the pause before each further try; `note(try, tries, why)` is told before each
    /// pause. What the server itself refused, and a certificate that is not ours (RF-203), come back at once. After the
    /// last try the error keeps its code and says how many tries it took.
    pub fn call_retry(&self, method: &str, path: &str, token: Option<&str>, body: Option<&Value>, waits: &[Duration], note: &mut dyn FnMut(usize, usize, &str)) -> Result<Value, String> {
        let tries = waits.len() + 1;
        let mut last = String::new();
        for k in 0..tries {
            match self.call(method, path, token, body) {
                Ok(v) => return Ok(v),
                Err(e) => {
                    if !retryable(&e) {
                        return Err(e);
                    }
                    last = e;
                    if let Some(w) = waits.get(k) {
                        note(k + 1, tries, &last);
                        std::thread::sleep(*w);
                    }
                }
            }
        }
        let code = code_of(&last).unwrap_or("RF-202").to_string();
        let detail = last.split_once('|').map(|x| x.1).unwrap_or(&last).to_string();
        Err(coded(&code, format!("{} (tried {} times)", detail, tries)))
    }

    /// (launcher 0.18.3) A request whose answer is only looked at: its status whatever it is, its Date and Location
    /// headers; Err only when no answer came (coded)
    pub fn probe(&self, method: &str, url_or_path: &str) -> Result<Probe, String> {
        let url = if url_or_path.starts_with("http") { url_or_path.to_string() } else { format!("{}{}", self.base, url_or_path) };
        let r = self.agent.request(method, &url).call();
        let r = match r {
            Ok(r) => r,
            Err(ureq::Error::Status(_, r)) => r,
            Err(ureq::Error::Transport(t)) => return Err(coded(transport_code(&t), t)),
        };
        Ok(Probe { status: r.status(), date: r.header("date").map(str::to_string), location: r.header("location").map(str::to_string) })
    }

    pub fn post_bytes(&self, path: &str, token: &str, bytes: &[u8]) -> Result<Value, String> {
        Self::answer(self.request("POST", path, Some(token)).set("Content-Type", "application/octet-stream").send_bytes(bytes))
    }

    /// A GET of bytes (a live replay's part, a map's preview): the bytes and the answer's headers `want` (lower case).
    pub fn get_bytes(&self, path: &str, token: Option<&str>, want: &[&str]) -> Result<(Vec<u8>, Vec<String>), String> {
        let r = self.request("GET", path, token).call();
        let r = match r {
            Ok(r) => r,
            Err(e) => return Err(fail_text(e)),
        };
        let heads = want.iter().map(|h| r.header(h).unwrap_or("").to_string()).collect();
        let mut out = Vec::new();
        r.into_reader().take(64 * 1024 * 1024).read_to_end(&mut out).map_err(|e| format!("the download broke off: {}", e))?;
        Ok((out, heads))
    }

    /// A file downloaded to `to` (through `to`.part, put in place whole): its SHA-256. `progress(done, total)`.
    pub fn download(&self, path: &str, token: Option<&str>, to: &Path, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<[u8; 32], String> {
        self.download_from(path, token, to, false, progress)
    }

    /// (launcher 0.18.3) The same; with `resume`, a `.part` left by a download that broke off is carried on from where
    /// it stopped (a Range request; a route that answers with the whole file starts it again). Only for files checked
    /// by their SHA-256 afterwards (the updates). Errors are coded: RF-2xx the route, RF-301 broke off part way (what
    /// came is kept), RF-303 the disk full, RF-304 the folder can't be written.
    pub fn download_from(&self, path: &str, token: Option<&str>, to: &Path, resume: bool, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<[u8; 32], String> {
        let part = to.with_extension("part");
        let have = if resume { std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0) } else { 0 };
        let mut req = self.request("GET", path, token);
        if have > 0 {
            req = req.set("Range", &format!("bytes={}-", have));
        }
        let r = match req.call() {
            Ok(r) => r,
            // (a part that is already whole, or isn't this file's: started again)
            Err(ureq::Error::Status(416, _)) if have > 0 => {
                let _ = std::fs::remove_file(&part);
                return self.download_from(path, token, to, false, progress);
            }
            Err(ureq::Error::Status(code, r)) if code < 500 => {
                let v: Value = r.into_json().unwrap_or(Value::Null);
                return Err(coded("RF-202", format!("the server has no such file ({}){}", code, v["error"].as_str().map(|e| format!(": {}", e)).unwrap_or_default())));
            }
            Err(e) => return Err(fail_text(e)),
        };
        let appending = have > 0 && r.status() == 206;
        let left = r.header("Content-Length").and_then(|v| v.parse::<u64>().ok());
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir).map_err(|e| coded(write_code(&e), format!("{}: {}", dir.display(), e)))?;
        }
        let mut sha = Sha256::new();
        let mut done = 0u64;
        let mut file = if appending {
            // (what came before, read into the digest first)
            let mut f = std::fs::File::open(&part).map_err(|e| coded("RF-304", format!("{}: {}", part.display(), e)))?;
            let mut buf = vec![0u8; 1 << 20];
            loop {
                let n = f.read(&mut buf).map_err(|e| coded("RF-304", format!("{}: {}", part.display(), e)))?;
                if n == 0 {
                    break;
                }
                sha.update(&buf[..n]);
                done += n as u64;
            }
            std::fs::OpenOptions::new().append(true).open(&part).map_err(|e| coded(write_code(&e), format!("{}: {}", part.display(), e)))?
        } else {
            std::fs::File::create(&part).map_err(|e| coded(write_code(&e), format!("{}: {}", part.display(), e)))?
        };
        let total = left.map(|l| l + done);
        let mut reader = r.into_reader();
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let n = reader.read(&mut buf).map_err(|e| coded("RF-301", format!("the download broke off after {} of {} bytes: {}", done, total.map(|t| t.to_string()).unwrap_or("?".into()), e)))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n]).map_err(|e| coded(write_code(&e), format!("{}: {}", part.display(), e)))?;
            sha.update(&buf[..n]);
            done += n as u64;
            progress(done, total);
        }
        drop(file);
        if let Some(t) = total {
            if t != done {
                if !resume {
                    let _ = std::fs::remove_file(&part);
                }
                return Err(coded("RF-301", format!("the download broke off ({} of {} bytes)", done, t)));
            }
        }
        let _ = std::fs::remove_file(to);
        std::fs::rename(&part, to).map_err(|e| coded(write_code(&e), format!("{}: {}", to.display(), e)))?;
        Ok(sha.finalize().into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // a self-signed certificate made for these tests (CN "Test Interceptor Root CA" as issuer and subject; O "Reforged Tests")
    const CERT_B64: &str = include_str!("../tests/cert.b64");

    fn b64(s: &str) -> Vec<u8> {
        let t: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
        let val = |c: u8| match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => 0 };
        let mut out = Vec::new();
        for q in t.chunks(4) {
            let n = q.iter().take_while(|&&c| c != b'=').count();
            let v: u32 = q.iter().map(|&c| val(c) as u32).fold(0, |a, x| (a << 6) | x) << (6 * (4 - q.len()));
            let bytes = [(v >> 16) as u8, (v >> 8) as u8, v as u8];
            out.extend_from_slice(&bytes[..n.saturating_sub(1)]);
        }
        out
    }

    #[test]
    fn certificate_names() {
        let der = b64(CERT_B64);
        assert_eq!(cert_name(&der, 3).as_deref(), Some("Test Interceptor Root CA"));
        assert_eq!(cert_name(&der, 5).as_deref(), Some("Test Interceptor Root CA"));
        assert_eq!(cert_name(&[0x30, 0x01], 3), None, "a broken certificate gives no name");
    }

    #[test]
    fn codes() {
        assert_eq!(code_of("RF-202|the server can't be reached"), Some("RF-202"));
        assert_eq!(code_of("RF-2020|x"), None);
        assert_eq!(code_of("Sign in first."), None);
        assert_eq!(tls_code(&rustls::Error::General(PIN_DIFFERS.into())), "RF-203", "a certificate other than the pinned one: intercepted");
        assert_eq!(tls_code(&rustls::Error::InvalidCertificate(rustls::CertificateError::UnknownIssuer)), "RF-203", "a public route's certificate no authority vouches for");
        assert_eq!(tls_code(&rustls::Error::InvalidCertificate(rustls::CertificateError::Expired)), "RF-204", "an expired one: the clock, likely");
        assert_eq!(tls_code(&rustls::Error::HandshakeNotComplete), "RF-204");
        let full = std::io::Error::from_raw_os_error(112);
        assert_eq!(write_code(&full), "RF-303");
        assert_eq!(write_code(&std::io::Error::from_raw_os_error(5)), "RF-304");
    }

    #[test]
    fn dates_and_proxies() {
        assert_eq!(http_date("Thu, 01 Jan 1970 00:00:10 GMT"), Some(10));
        assert_eq!(http_date("Thu, 10 Dec 2026 13:45:02 GMT"), Some(1796910302));
        assert_eq!(http_date("nonsense"), None);
        assert_eq!(proxy_from(true, "10.0.0.1:3128").as_deref(), Some("http://10.0.0.1:3128"));
        assert_eq!(proxy_from(true, "http=a:1;https=b:2").as_deref(), Some("http://b:2"));
        assert_eq!(proxy_from(true, "socks=c:3"), None);
        assert_eq!(proxy_from(false, "10.0.0.1:3128"), None);
    }

    // A route on this PC: a refused port is RF-202; an HTTP 503 is RF-205; a download that breaks off is RF-301 and
    // is carried on from where it stopped
    #[test]
    fn connection_codes_and_resume() {
        use std::io::{BufRead, BufReader};
        use std::net::TcpListener;
        // a port nobody listens on
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        let api = Api::with(&format!("http://127.0.0.1:{}", port), "", Duration::from_secs(2), Duration::from_secs(2)).unwrap();
        let e = api.call("GET", "/api/v1/updates", None, None).unwrap_err();
        assert_eq!(code_of(&e), Some("RF-202"), "{}", e);
        // a server: 503 once; then a file of 1000 bytes sent half and cut; then the rest on a Range request
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let body: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
        let b2 = body.clone();
        let t = std::thread::spawn(move || {
            for round in 0..3 {
                let (mut s, _) = l.accept().unwrap();
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut range = None;
                loop {
                    let mut line = String::new();
                    if r.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                        range = v.trim().trim_end_matches('-').parse::<usize>().ok();
                    }
                }
                match round {
                    0 => { let j = "{\"error\":\"maintenance now\"}"; let _ = s.write_all(format!("HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}", j.len(), j).as_bytes()); }
                    1 => { let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n"); let _ = s.write_all(&b2[..400]); }
                    _ => {
                        let from = range.unwrap_or(0);
                        let _ = s.write_all(format!("HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-999/1000\r\n\r\n", 1000 - from, from).as_bytes());
                        let _ = s.write_all(&b2[from..]);
                    }
                }
                let _ = s.flush();
            }
        });
        let api = Api::with(&format!("http://127.0.0.1:{}", port), "", Duration::from_secs(2), Duration::from_secs(2)).unwrap();
        let e = api.call("GET", "/api/v1/updates", None, None).unwrap_err();
        assert_eq!(code_of(&e), Some("RF-205"), "{}", e);
        let dir = std::env::temp_dir().join(format!("sc64-api-resume-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let to = dir.join("file.zip");
        let e = api.download_from("/files/file.zip", None, &to, true, &mut |_, _| {}).unwrap_err();
        assert_eq!(code_of(&e), Some("RF-301"), "{}", e);
        assert_eq!(std::fs::metadata(to.with_extension("part")).unwrap().len(), 400, "what came is kept");
        let sha = api.download_from("/files/file.zip", None, &to, true, &mut |_, _| {}).unwrap();
        t.join().unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), body, "carried on from byte 400");
        assert_eq!(hex(&sha), hex(&Sha256::digest(&body)), "its digest is the whole file's");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (lobby8) The server's start check is tried again when the connection is cut (a TLS handshake that ends at once, as in
    // players' report 17.12): two connections closed with nothing sent, then the answer; a server that never answers is
    // given up on with its code and the number of tries; the server's own refusal is not tried again
    #[test]
    fn start_check_is_retried() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            for round in 0..3 {
                let (mut s, _) = l.accept().unwrap();
                if round < 2 {
                    drop(s); // (cut at once, nothing sent)
                    continue;
                }
                let mut r = BufReader::new(s.try_clone().unwrap());
                loop {
                    let mut line = String::new();
                    if r.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                }
                let j = "{\"relay_port\":16501}";
                let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}", j.len(), j).as_bytes());
            }
        });
        let api = Api::with(&format!("http://127.0.0.1:{}", port), "", Duration::from_secs(2), Duration::from_secs(2)).unwrap();
        let mut told = Vec::new();
        let v = api.call_retry("GET", "/api/v1/info", None, None, &[Duration::from_millis(10), Duration::from_millis(10), Duration::from_millis(10)], &mut |k, n, _| told.push((k, n))).unwrap();
        t.join().unwrap();
        assert_eq!(v["relay_port"], 16501);
        assert_eq!(told, vec![(1, 4), (2, 4)], "each retry is told before its pause");
        // nobody listens: every try fails, the code is kept and the tries counted
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead = free.local_addr().unwrap().port();
        drop(free);
        let api = Api::with(&format!("http://127.0.0.1:{}", dead), "", Duration::from_secs(2), Duration::from_secs(2)).unwrap();
        let mut n = 0;
        let e = api.call_retry("GET", "/api/v1/info", None, None, &[Duration::from_millis(5), Duration::from_millis(5)], &mut |_, _, _| n += 1).unwrap_err();
        assert_eq!(code_of(&e), Some("RF-202"), "{}", e);
        assert!(e.contains("(tried 3 times)"), "{}", e);
        assert_eq!(n, 2);
        // the server's own refusal (a 4xx with its reason) comes back at once, once
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
            }
            let j = "{\"error\":\"Sign in first.\"}";
            let _ = s.write_all(format!("HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}", j.len(), j).as_bytes());
        });
        let api = Api::with(&format!("http://127.0.0.1:{}", port), "", Duration::from_secs(2), Duration::from_secs(2)).unwrap();
        let mut n = 0;
        let e = api.call_retry("GET", "/api/v1/info", None, None, &[Duration::from_millis(5)], &mut |_, _, _| n += 1).unwrap_err();
        t.join().unwrap();
        assert_eq!((e.as_str(), n), ("Sign in first.", 0));
        assert!(retryable("RF-202|x") && retryable("RF-205|x") && !retryable("RF-203|x") && !retryable("Sign in first."));
    }
}
