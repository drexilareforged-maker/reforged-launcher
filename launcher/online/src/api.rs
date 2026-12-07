// Our server's API (server/src/api.rs), over HTTPS with the server's own certificate pinned by its SHA-256: no
// certificate authority or domain name is needed, and no other server can stand in for ours. Plain HTTP is taken only
// for a server on this PC (tests).
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;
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
            Err(rustls::Error::General("this isn't the game server this launcher knows (its certificate differs)".into()))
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

impl Api {
    /// `base` as "https://host:port" (or "http://127.0.0.1:port" for a server on this PC); `pin` the server
    /// certificate's SHA-256 in hex.
    pub fn new(base: &str, pin: &str) -> Result<Api, String> {
        let base = base.trim().trim_end_matches('/').to_string();
        let mut b = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(45)).timeout_write(Duration::from_secs(60));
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
            Err(ureq::Error::Status(code, r)) => {
                let v: Value = r.into_json().unwrap_or(Value::Null);
                Err(v["error"].as_str().map(str::to_string).unwrap_or_else(|| format!("the server answered {}", code)))
            }
            Err(e) => Err(format!("the server can't be reached: {}", e)),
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

    pub fn post_bytes(&self, path: &str, token: &str, bytes: &[u8]) -> Result<Value, String> {
        Self::answer(self.request("POST", path, Some(token)).set("Content-Type", "application/octet-stream").send_bytes(bytes))
    }

    /// A GET of bytes (a live replay's part, a map's preview): the bytes and the answer's headers `want` (lower case).
    pub fn get_bytes(&self, path: &str, token: Option<&str>, want: &[&str]) -> Result<(Vec<u8>, Vec<String>), String> {
        let r = self.request("GET", path, token).call();
        let r = match r {
            Ok(r) => r,
            Err(ureq::Error::Status(code, r)) => {
                let v: Value = r.into_json().unwrap_or(Value::Null);
                return Err(v["error"].as_str().map(str::to_string).unwrap_or_else(|| format!("the server answered {}", code)));
            }
            Err(e) => return Err(format!("the server can't be reached: {}", e)),
        };
        let heads = want.iter().map(|h| r.header(h).unwrap_or("").to_string()).collect();
        let mut out = Vec::new();
        r.into_reader().take(64 * 1024 * 1024).read_to_end(&mut out).map_err(|e| format!("the download broke off: {}", e))?;
        Ok((out, heads))
    }

    /// A file downloaded to `to` (through `to`.part, put in place whole): its SHA-256. `progress(done, total)`.
    pub fn download(&self, path: &str, token: Option<&str>, to: &Path, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<[u8; 32], String> {
        let r = self.request("GET", path, token).call().map_err(|e| match e {
            ureq::Error::Status(code, _) => format!("the server has no such file ({})", code),
            e => format!("the server can't be reached: {}", e),
        })?;
        let total = r.header("Content-Length").and_then(|v| v.parse::<u64>().ok());
        let part = to.with_extension("part");
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
        }
        let mut file = std::fs::File::create(&part).map_err(|e| format!("{}: {}", part.display(), e))?;
        let mut reader = r.into_reader();
        let mut sha = Sha256::new();
        let mut buf = vec![0u8; 256 * 1024];
        let mut done = 0u64;
        loop {
            let n = reader.read(&mut buf).map_err(|e| format!("the download broke off: {}", e))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n]).map_err(|e| format!("{}: {}", part.display(), e))?;
            sha.update(&buf[..n]);
            done += n as u64;
            progress(done, total);
        }
        drop(file);
        if let Some(t) = total {
            if t != done {
                let _ = std::fs::remove_file(&part);
                return Err(format!("the download broke off ({} of {} bytes)", done, t));
            }
        }
        let _ = std::fs::remove_file(to);
        std::fs::rename(&part, to).map_err(|e| format!("{}: {}", to.display(), e))?;
        Ok(sha.finalize().into())
    }
}
