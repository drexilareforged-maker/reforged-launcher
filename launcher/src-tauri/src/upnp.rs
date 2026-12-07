// The home router's port for a game hosted over the internet (UPnP IGD, the way most games open one): find the
// router on this network (SSDP), read its description, and ask it for its internet address, or to forward a port
// to this PC, or to stop. Only the router on this PC's own network is spoken to, over plain HTTP on a private
// address; nothing goes to the internet. Opening or closing a port changes the router's settings, so the launcher
// does that only when the player clicks.
//
// Not every router has UPnP turned on; then the page says how to forward the port by hand.
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub struct Gateway {
    pub control: String,   // the service's control URL, http://192.168.1.1:5000/ctl/IPConn
    pub service: String,   // urn:schemas-upnp-org:service:WANIPConnection:1 (or :2, or WANPPPConnection:1)
    pub local_ip: String,  // this PC's address toward the router, the one the port is forwarded to
    pub name: String,      // the router's friendlyName, for the page ("" when it gives none)
}

const SEARCHES: [&str; 3] = [
    "urn:schemas-upnp-org:device:InternetGatewayDevice:1",
    "urn:schemas-upnp-org:device:InternetGatewayDevice:2",
    "urn:schemas-upnp-org:service:WANIPConnection:1",
];
const SERVICES: [&str; 3] = [
    "urn:schemas-upnp-org:service:WANIPConnection:2",
    "urn:schemas-upnp-org:service:WANIPConnection:1",
    "urn:schemas-upnp-org:service:WANPPPConnection:1",
];
const MAX_BODY: usize = 1 << 20;

pub fn search_message(st: &str) -> String {
    format!("M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {}\r\n\r\n", st)
}

// An SSDP answer's LOCATION header
pub fn location_of(answer: &str) -> Option<String> {
    answer.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim().eq_ignore_ascii_case("location").then(|| v.trim().to_string())
    })
}

// http://host:port/path -> (host, port, path)
pub fn split_url(url: &str) -> Option<(String, u16, String)> {
    let rest = url.strip_prefix("http://")?;
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse().ok()?),
        None => (hostport.to_string(), 80),
    };
    (!host.is_empty()).then_some((host, port, path))
}

// only a router on this network: a private IPv4 address (10/8, 172.16/12, 192.168/16, or 169.254/16)
pub fn private_host(host: &str) -> bool {
    host.parse::<Ipv4Addr>().map(|ip| ip.is_private() || ip.is_link_local()).unwrap_or(false)
}

// The text of the first <tag>...</tag> in `xml` (no namespaces in the way: "s:Body" is found as written)
pub fn tag<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{}>", name);
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&format!("</{}>", name))? + start;
    Some(xml[start..end].trim())
}

// The router's description -> (service type, control URL made whole, friendly name)
pub fn service_of(xml: &str, location: &str) -> Option<(String, String, String)> {
    let base = tag(xml, "URLBase").map(str::to_string).unwrap_or_else(|| {
        let (h, p, _) = split_url(location).unwrap_or_default();
        format!("http://{}:{}", h, p)
    });
    let base = base.trim_end_matches('/').to_string();
    for wanted in SERVICES {
        let mut rest = xml;
        while let Some(i) = rest.find("<service>") {
            let after = &rest[i + 9..];
            let Some(end) = after.find("</service>") else { break };
            let block = &after[..end];
            if tag(block, "serviceType") == Some(wanted) {
                let ctl = tag(block, "controlURL")?;
                let url = if ctl.starts_with("http://") { ctl.to_string() }
                          else if ctl.starts_with('/') { format!("{}{}", base, ctl) }
                          else { format!("{}/{}", base, ctl) };
                let name = tag(xml, "friendlyName").unwrap_or("").to_string();
                return Some((wanted.to_string(), url, name));
            }
            rest = &after[end..];
        }
    }
    None
}

pub fn soap_body(service: &str, action: &str, args: &[(&str, String)]) -> String {
    let mut inner = String::new();
    for (k, v) in args {
        inner.push_str(&format!("<{k}>{}</{k}>", xml_escape(v)));
    }
    format!("<?xml version=\"1.0\"?>\r\n<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
             s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:{action} xmlns:u=\"{service}\">{inner}\
             </u:{action}></s:Body></s:Envelope>\r\n")
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

// One HTTP/1.1 request to the router; (status, body, this PC's address on that connection)
fn http(url: &str, method: &str, headers: &[(&str, String)], body: &str) -> Result<(u16, String, String), String> {
    let (host, port, path) = split_url(url).ok_or_else(|| format!("not a router address: {}", url))?;
    if !private_host(&host) {
        return Err(format!("the router's address isn't on this network: {}", host));
    }
    let addr: SocketAddr = (host.as_str(), port).to_socket_addrs().map_err(|e| e.to_string())?.next().ok_or("no address")?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(|e| format!("the router didn't answer: {}", e))?;
    s.set_read_timeout(Some(Duration::from_secs(5))).ok();
    s.set_write_timeout(Some(Duration::from_secs(5))).ok();
    let local = s.local_addr().map(|a| a.ip().to_string()).unwrap_or_default();
    let mut req = format!("{} {} HTTP/1.1\r\nHost: {}:{}\r\nConnection: close\r\nUser-Agent: SupCom64/0.1 UPnP/1.1\r\n", method, path, host, port);
    for (k, v) in headers {
        req.push_str(&format!("{}: {}\r\n", k, v));
    }
    req.push_str(&format!("Content-Length: {}\r\n\r\n{}", body.len(), body));
    s.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    s.take(MAX_BODY as u64).read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let (status, text) = parse_response(&String::from_utf8_lossy(&raw))?;
    Ok((status, text, local))
}

// "HTTP/1.1 200 OK\r\n...\r\n\r\nbody" -> (200, body), a chunked body put together
pub fn parse_response(raw: &str) -> Result<(u16, String), String> {
    let (head, body) = raw.split_once("\r\n\r\n").ok_or("the router's answer was cut short")?;
    let status = head.split_whitespace().nth(1).and_then(|s| s.parse().ok()).ok_or("the router's answer has no status")?;
    let chunked = head.lines().any(|l| {
        l.split_once(':').map(|(k, v)| k.trim().eq_ignore_ascii_case("transfer-encoding") && v.trim().eq_ignore_ascii_case("chunked")).unwrap_or(false)
    });
    if !chunked {
        return Ok((status, body.to_string()));
    }
    let mut out = String::new();
    let mut rest = body;
    while let Some((size, after)) = rest.split_once("\r\n") {
        let n = usize::from_str_radix(size.trim().split(';').next().unwrap_or("0"), 16).unwrap_or(0);
        if n == 0 || after.len() < n {
            break;
        }
        out.push_str(&after[..n]);
        rest = after[n..].trim_start_matches("\r\n");
    }
    Ok((status, out))
}

// Find the router: SSDP on this network for up to `wait`, then its description
pub fn discover(wait: Duration) -> Result<Gateway, String> {
    // (bound to this PC's address toward its default route, so that the search goes out on that network: bound to
    // 0.0.0.0, Windows may send multicast out of a virtual adapter instead)
    let local = UdpSocket::bind("0.0.0.0:0").ok()
        .and_then(|s| s.connect("192.0.2.1:9").ok().and_then(|_| s.local_addr().ok()))
        .map(|a| a.ip().to_string()).unwrap_or_else(|| "0.0.0.0".into());
    let sock = UdpSocket::bind((local.as_str(), 0)).or_else(|_| UdpSocket::bind("0.0.0.0:0")).map_err(|e| e.to_string())?;
    sock.set_read_timeout(Some(Duration::from_millis(250))).ok();
    for st in SEARCHES {
        let _ = sock.send_to(search_message(st).as_bytes(), "239.255.255.250:1900");
    }
    let deadline = Instant::now() + wait;
    let mut tried = Vec::new();
    let mut buf = [0u8; 2048];
    while Instant::now() < deadline {
        let Ok((n, from)) = sock.recv_from(&mut buf) else { continue };
        let answer = String::from_utf8_lossy(&buf[..n]).to_string();
        let Some(location) = location_of(&answer) else { continue };
        if tried.contains(&location) {
            continue;
        }
        tried.push(location.clone());
        // (the description must come from the device that answered)
        match split_url(&location) {
            Some((h, _, _)) if h == from.ip().to_string() => {}
            _ => continue,
        }
        if let Ok((200, xml, local)) = http(&location, "GET", &[], "") {
            if let Some((service, control, name)) = service_of(&xml, &location) {
                return Ok(Gateway { control, service, local_ip: local, name });
            }
        }
    }
    Err("No router on this network answered for UPnP. It may be turned off in the router's settings.".into())
}

fn call(g: &Gateway, action: &str, args: &[(&str, String)]) -> Result<String, String> {
    let body = soap_body(&g.service, action, args);
    let headers = [
        ("Content-Type", "text/xml; charset=\"utf-8\"".to_string()),
        ("SOAPAction", format!("\"{}#{}\"", g.service, action)),
    ];
    let (status, text, _) = http(&g.control, "POST", &headers, &body)?;
    if status == 200 {
        return Ok(text);
    }
    let code = tag(&text, "errorCode").unwrap_or("?");
    let what = tag(&text, "errorDescription").unwrap_or("no reason given");
    Err(format!("the router refused ({} {}: {})", status, code, what))
}

pub fn external_ip(g: &Gateway) -> Result<String, String> {
    let text = call(g, "GetExternalIPAddress", &[])?;
    tag(&text, "NewExternalIPAddress").map(str::to_string).filter(|s| !s.is_empty())
        .ok_or_else(|| "the router gave no internet address".into())
}

pub fn mapping_args(g: &Gateway, port: u16, protocol: &str, lease: u32) -> Vec<(&'static str, String)> {
    vec![
        ("NewRemoteHost", String::new()),
        ("NewExternalPort", port.to_string()),
        ("NewProtocol", protocol.to_string()),
        ("NewInternalPort", port.to_string()),
        ("NewInternalClient", g.local_ip.clone()),
        ("NewEnabled", "1".to_string()),
        ("NewPortMappingDescription", "Supreme Commander Reforged game".to_string()),
        ("NewLeaseDuration", lease.to_string()),
    ]
}

// Forward `port` to this PC. Some routers take only leases without an end, some only leases with one: a day
// first, then none.
pub fn add_mapping(g: &Gateway, port: u16, protocol: &str) -> Result<(), String> {
    match call(g, "AddPortMapping", &mapping_args(g, port, protocol, 86400)) {
        Ok(_) => Ok(()),
        Err(_) => call(g, "AddPortMapping", &mapping_args(g, port, protocol, 0)).map(|_| ()),
    }
}

pub fn delete_mapping(g: &Gateway, port: u16, protocol: &str) -> Result<(), String> {
    call(g, "DeletePortMapping", &[
        ("NewRemoteHost", String::new()), ("NewExternalPort", port.to_string()), ("NewProtocol", protocol.to_string()),
    ]).map(|_| ())
}

// Whether `port` is forwarded to this PC now (GetSpecificPortMappingEntry)
pub fn mapped_here(g: &Gateway, port: u16, protocol: &str) -> bool {
    call(g, "GetSpecificPortMappingEntry", &[
        ("NewRemoteHost", String::new()), ("NewExternalPort", port.to_string()), ("NewProtocol", protocol.to_string()),
    ]).map(|t| tag(&t, "NewInternalClient") == Some(g.local_ip.as_str())).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESC: &str = r#"<?xml version="1.0"?><root xmlns="urn:schemas-upnp-org:device-1-0"><device>
        <deviceType>urn:schemas-upnp-org:device:InternetGatewayDevice:1</deviceType><friendlyName>Home Router</friendlyName>
        <deviceList><device><deviceList><device><serviceList>
        <service><serviceType>urn:schemas-upnp-org:service:WANCommonInterfaceConfig:1</serviceType><controlURL>/ctl/CmnIfCfg</controlURL></service>
        <service><serviceType>urn:schemas-upnp-org:service:WANIPConnection:1</serviceType><serviceId>urn:upnp-org:serviceId:WANIPConn1</serviceId>
        <controlURL>/ctl/IPConn</controlURL><eventSubURL>/evt/IPConn</eventSubURL></service>
        </serviceList></device></deviceList></device></deviceList></device></root>"#;

    #[test]
    fn ssdp_and_description() {
        let answer = "HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=120\r\nST: urn:schemas-upnp-org:device:InternetGatewayDevice:1\r\nLocation: http://192.168.1.1:5000/rootDesc.xml\r\n\r\n";
        assert_eq!(location_of(answer).as_deref(), Some("http://192.168.1.1:5000/rootDesc.xml"));
        assert_eq!(split_url("http://192.168.1.1:5000/rootDesc.xml"), Some(("192.168.1.1".into(), 5000, "/rootDesc.xml".into())));
        assert_eq!(split_url("http://10.0.0.1"), Some(("10.0.0.1".into(), 80, "/".into())));
        let (svc, ctl, name) = service_of(DESC, "http://192.168.1.1:5000/rootDesc.xml").unwrap();
        assert_eq!(svc, "urn:schemas-upnp-org:service:WANIPConnection:1");
        assert_eq!(ctl, "http://192.168.1.1:5000/ctl/IPConn");
        assert_eq!(name, "Home Router");
        let with_base = DESC.replace("<device>", "<URLBase>http://192.168.1.1:49000/</URLBase><device>");
        assert_eq!(service_of(&with_base, "http://192.168.1.1:5000/x.xml").unwrap().1, "http://192.168.1.1:49000/ctl/IPConn");
        assert!(service_of("<root></root>", "http://192.168.1.1/").is_none());
        assert!(search_message("urn:x").contains("ST: urn:x\r\n") && search_message("urn:x").ends_with("\r\n\r\n"));
    }

    #[test]
    fn only_this_network() {
        for ok in ["192.168.1.1", "10.0.0.138", "172.16.0.1", "172.31.255.254", "169.254.1.1"] {
            assert!(private_host(ok), "{}", ok);
        }
        for bad in ["8.8.8.8", "172.32.0.1", "router.example.com", "", "192.168.1.1.evil"] {
            assert!(!private_host(bad), "{}", bad);
        }
        assert!(http("http://8.8.8.8/x", "GET", &[], "").unwrap_err().contains("isn't on this network"));
    }

    // (by hand, on a PC whose router has UPnP: it only reads, and prints no address)
    #[test]
    #[ignore]
    fn live_router() {
        match discover(Duration::from_secs(3)) {
            Ok(g) => {
                println!("router: {:?}, service {}, control on a private address: {}", g.name, g.service,
                         split_url(&g.control).map(|(h, _, _)| private_host(&h)).unwrap_or(false));
                let ip = external_ip(&g);
                println!("internet address given: {}", ip.as_ref().map(|_| "yes").unwrap_or("no"));
                if let Err(e) = ip { println!("  ({})", e); }
                println!("port 16010 forwarded here now: {}", mapped_here(&g, 16010, "UDP"));
            }
            Err(e) => println!("no router: {}", e),
        }
    }

    #[test]
    fn soap() {
        let g = Gateway { control: "http://192.168.1.1:5000/ctl/IPConn".into(), service: SERVICES[1].into(),
                          local_ip: "192.168.1.77".into(), name: String::new() };
        let body = soap_body(&g.service, "AddPortMapping", &mapping_args(&g, 16010, "UDP", 86400));
        assert!(body.contains("<u:AddPortMapping xmlns:u=\"urn:schemas-upnp-org:service:WANIPConnection:1\">"), "{}", body);
        assert!(body.contains("<NewExternalPort>16010</NewExternalPort>") && body.contains("<NewProtocol>UDP</NewProtocol>"));
        assert!(body.contains("<NewInternalClient>192.168.1.77</NewInternalClient>") && body.contains("<NewLeaseDuration>86400</NewLeaseDuration>"));
        assert!(soap_body("s", "A", &[("X", "<a&b>".into())]).contains("<X>&lt;a&amp;b&gt;</X>"));
        let ok = "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\n\r\n<s:Envelope><s:Body><u:GetExternalIPAddressResponse><NewExternalIPAddress>203.0.113.7</NewExternalIPAddress></u:GetExternalIPAddressResponse></s:Body></s:Envelope>";
        let (status, text) = parse_response(ok).unwrap();
        assert_eq!((status, tag(&text, "NewExternalIPAddress")), (200, Some("203.0.113.7")));
        let chunked = "HTTP/1.1 500 Internal Server Error\r\nTransfer-Encoding: chunked\r\n\r\n1a\r\n<errorCode>718</errorCode>\r\nf\r\n<x>conflict</x>\r\n0\r\n\r\n";
        let (status, text) = parse_response(chunked).unwrap();
        assert_eq!(status, 500);
        assert_eq!(tag(&text, "errorCode"), Some("718"));
        assert!(text.ends_with("<x>conflict</x>"), "{}", text);
    }
}
