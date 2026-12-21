//! The PROXY protocol (HAProxy, versions 1 and 2): a proxy in front of the server (an edge
//! machine forwarding port 70) starts each connection with a header that tells the
//! client's address. It is read only from the trusted sources ([`Trusted`]): from them a
//! connection must start with it, from anyone else it is never looked for (their bytes are
//! the request). Only the header is taken: version 2 is read by its length, exactly; the
//! request bytes that came after a version 1 line are handed back with the address.
//!
//! Version 2 `LOCAL` (the proxy's own connection, e.g. a health check), version 1
//! `UNKNOWN` and addresses that are not IPv4 or IPv6 (`AF_UNSPEC`, `AF_UNIX`) mean the
//! connection's own peer. TLVs after the addresses are skipped.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::str::FromStr;
use tokio::io::{AsyncRead, AsyncReadExt};

/// The 12 bytes a version 2 header starts with.
const V2_SIGNATURE: [u8; 12] = *b"\r\n\r\n\0\r\nQUIT\n";

/// The longest version 2 header taken: 16 bytes and its addresses and TLVs (IPv6 needs 36;
/// a proxy's TLVs — an ID, a CRC, ALPN — fit well).
pub const V2_MAX: usize = 512;

/// The longest version 1 line, CRLF included (the specification's own limit).
pub const V1_MAX: usize = 107;

/// A CIDR block (`192.0.2.7/32`, `2001:db8::/32`; a bare address is one host).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cidr {
    net: IpAddr,
    bits: u8,
}

impl Cidr {
    pub fn contains(&self, ip: IpAddr) -> bool {
        match (self.net, ip.to_canonical()) {
            (IpAddr::V4(n), IpAddr::V4(a)) => {
                prefix(n.to_bits().into(), a.to_bits().into(), self.bits, 32)
            }
            (IpAddr::V6(n), IpAddr::V6(a)) => prefix(n.to_bits(), a.to_bits(), self.bits, 128),
            _ => false,
        }
    }
}

/// Whether the first `bits` of `a` and `b` (numbers `width` bits wide) are equal.
fn prefix(a: u128, b: u128, bits: u8, width: u8) -> bool {
    bits == 0 || (a ^ b) >> (width - bits) == 0
}

impl FromStr for Cidr {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let bad = || format!("{s:?}: не адрес/длина маски (192.0.2.7/32, 2001:db8::/32)");
        let (addr, bits) = match s.trim().split_once('/') {
            Some((a, b)) => (a, Some(b)),
            None => (s.trim(), None),
        };
        let net: IpAddr = addr.parse().map_err(|_| bad())?;
        let net = net.to_canonical();
        let width = if net.is_ipv4() { 32 } else { 128 };
        let bits = match bits {
            None => width,
            Some(b) => b
                .parse::<u8>()
                .ok()
                .filter(|&b| b <= width)
                .ok_or_else(bad)?,
        };
        Ok(Cidr { net, bits })
    }
}

impl std::fmt::Display for Cidr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.net, self.bits)
    }
}

/// The sources a PROXY header is taken from; empty: none (the default).
#[derive(Clone, Debug, Default)]
pub struct Trusted(Vec<Cidr>);

impl Trusted {
    /// A list of CIDR blocks, separated by commas or white space.
    pub fn parse(s: &str) -> Result<Trusted, String> {
        s.split(|c: char| c == ',' || c.is_whitespace())
            .filter(|p| !p.is_empty())
            .map(Cidr::from_str)
            .collect::<Result<_, _>>()
            .map(Trusted)
    }

    pub fn extend(&mut self, other: Trusted) {
        self.0.extend(other.0);
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        self.0.iter().any(|c| c.contains(ip))
    }
}

impl std::fmt::Display for Trusted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, c) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{c}")?;
        }
        Ok(())
    }
}

/// What a header said: the client's address (none: the connection's own peer), and the
/// bytes read after it (the start of the request; only after a version 1 line).
#[derive(Debug, PartialEq, Eq)]
pub struct Header {
    pub client: Option<SocketAddr>,
    pub rest: Vec<u8>,
}

fn invalid(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

/// Reads a PROXY header (version 1 or 2) from the start of `r`. An error: none there, or a
/// broken one, or the connection closed before its end (the caller bounds the time).
pub async fn read(r: &mut (impl AsyncRead + Unpin)) -> io::Result<Header> {
    // both versions are told apart by the first byte: `P` (version 1), `\r` (version 2)
    let mut head = [0u8; 16];
    r.read_exact(&mut head[..1]).await?;
    match head[0] {
        b'\r' => {
            r.read_exact(&mut head[1..]).await?;
            v2(r, &head).await
        }
        b'P' => v1(r).await,
        _ => Err(invalid("нет заголовка")),
    }
}

/// Version 2: the 16 bytes read, then exactly its length.
async fn v2(r: &mut (impl AsyncRead + Unpin), head: &[u8; 16]) -> io::Result<Header> {
    if head[..12] != V2_SIGNATURE {
        return Err(invalid("нет заголовка (подпись v2)"));
    }
    if head[12] >> 4 != 2 {
        return Err(invalid(format!("v2: версия {}", head[12] >> 4)));
    }
    let len = usize::from(u16::from_be_bytes([head[14], head[15]]));
    if 16 + len > V2_MAX {
        return Err(invalid(format!(
            "v2: заголовок {} байт, больше {V2_MAX}",
            16 + len
        )));
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body).await?;
    let client = match head[12] & 0x0f {
        // LOCAL: the proxy's own connection
        0 => None,
        1 => match head[13] >> 4 {
            // AF_INET, AF_INET6 (over TCP or UDP: the address is what matters)
            1 => {
                let a = body
                    .get(..12)
                    .ok_or_else(|| invalid("v2: мало байт для IPv4"))?;
                let ip = Ipv4Addr::new(a[0], a[1], a[2], a[3]);
                Some(SocketAddr::new(ip.into(), u16::from_be_bytes([a[8], a[9]])))
            }
            2 => {
                let a = body
                    .get(..36)
                    .ok_or_else(|| invalid("v2: мало байт для IPv6"))?;
                let mut ip = [0u8; 16];
                ip.copy_from_slice(&a[..16]);
                let ip = Ipv6Addr::from(ip);
                Some(SocketAddr::new(
                    ip.into(),
                    u16::from_be_bytes([a[32], a[33]]),
                ))
            }
            // AF_UNSPEC, AF_UNIX: no address to take
            0 | 3 => None,
            f => return Err(invalid(format!("v2: семейство адресов {f}"))),
        },
        c => return Err(invalid(format!("v2: команда {c}"))),
    };
    Ok(Header {
        client,
        rest: Vec::new(),
    })
}

/// Version 1: a text line up to CRLF, at most [`V1_MAX`] bytes; `P` already read. The
/// bytes read past the line are the request's.
async fn v1(r: &mut (impl AsyncRead + Unpin)) -> io::Result<Header> {
    let mut buf = Vec::with_capacity(V1_MAX + 1);
    buf.push(b'P');
    let mut chunk = [0u8; V1_MAX];
    let end = loop {
        if let Some(i) = buf.windows(2).position(|w| w == b"\r\n") {
            break i;
        }
        if buf.len() >= V1_MAX {
            return Err(invalid(format!("v1: нет конца строки в {V1_MAX} байтах")));
        }
        let n = r.read(&mut chunk[..V1_MAX - buf.len() + 1]).await?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    if end + 2 > V1_MAX {
        return Err(invalid(format!("v1: строка длиннее {V1_MAX} байт")));
    }
    let rest = buf.split_off(end + 2);
    let line = std::str::from_utf8(&buf[..end]).map_err(|_| invalid("v1: не текст"))?;
    let words: Vec<&str> = line.split(' ').collect();
    let client = match words.as_slice() {
        ["PROXY", "UNKNOWN", ..] => None,
        [
            "PROXY",
            family @ ("TCP4" | "TCP6"),
            src,
            _dst,
            sport,
            _dport,
        ] => {
            let ip: IpAddr = src
                .parse()
                .map_err(|_| invalid(format!("v1: адрес {src:?}")))?;
            if ip.is_ipv4() != (*family == "TCP4") {
                return Err(invalid(format!("v1: {src} не {family}")));
            }
            let port: u16 = sport
                .parse()
                .map_err(|_| invalid(format!("v1: порт {sport:?}")))?;
            Some(SocketAddr::new(ip, port))
        }
        _ => return Err(invalid("нет заголовка (строка v1)")),
    };
    Ok(Header { client, rest })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn cidr() {
        let t = Trusted::parse("192.0.2.7/32, 198.51.100.0/24 2001:db8::/32").unwrap();
        assert!(t.contains(ip("192.0.2.7")));
        assert!(t.contains(ip("::ffff:192.0.2.7")));
        assert!(!t.contains(ip("192.0.2.8")));
        assert!(t.contains(ip("198.51.100.200")));
        assert!(t.contains(ip("2001:db8::1")));
        assert!(!t.contains(ip("2001:db9::1")));
        assert!(Trusted::parse("").unwrap().is_empty());
        assert!(
            Trusted::parse("0.0.0.0/0")
                .unwrap()
                .contains(ip("203.0.113.1"))
        );
        assert!(
            Cidr::from_str("192.0.2.7")
                .unwrap()
                .contains(ip("192.0.2.7"))
        );
        for bad in ["192.0.2.7/33", "2001:db8::/129", "host/24", "192.0.2.7/x"] {
            assert!(Trusted::parse(bad).is_err(), "{bad}");
        }
        assert_eq!(
            Trusted::parse("192.0.2.7,2001:db8::/32")
                .unwrap()
                .to_string(),
            "192.0.2.7/32, 2001:db8::/32"
        );
    }

    async fn parse(bytes: &[u8]) -> io::Result<Header> {
        let mut r = bytes;
        read(&mut r).await
    }

    fn v2_header(cmd: u8, fam: u8, body: &[u8]) -> Vec<u8> {
        let mut h = V2_SIGNATURE.to_vec();
        h.extend([0x20 | cmd, fam]);
        h.extend((body.len() as u16).to_be_bytes());
        h.extend(body);
        h
    }

    #[tokio::test]
    async fn version_2() {
        // TCP4 192.0.2.7:40000 → 198.51.100.1:70, and a TLV after it
        let mut body = vec![192, 0, 2, 7, 198, 51, 100, 1];
        body.extend(40000u16.to_be_bytes());
        body.extend(70u16.to_be_bytes());
        body.extend([0x04, 0, 4, 1, 2, 3, 4]);
        let mut all = v2_header(1, 0x11, &body);
        all.extend(b"/\r\n");
        let mut r = &all[..];
        let h = read(&mut r).await.unwrap();
        assert_eq!(h.client, Some("192.0.2.7:40000".parse().unwrap()));
        assert!(h.rest.is_empty());
        // only the header was taken
        assert_eq!(r, b"/\r\n");

        let mut body6 = ip_bytes("2001:db8::7");
        body6.extend(ip_bytes("2001:db8::1"));
        body6.extend(1234u16.to_be_bytes());
        body6.extend(70u16.to_be_bytes());
        let h = parse(&v2_header(1, 0x21, &body6)).await.unwrap();
        assert_eq!(h.client, Some("[2001:db8::7]:1234".parse().unwrap()));

        // LOCAL, AF_UNSPEC: the peer's own
        assert_eq!(parse(&v2_header(0, 0x00, &[])).await.unwrap().client, None);
        assert_eq!(parse(&v2_header(1, 0x00, &[])).await.unwrap().client, None);
        // too short for its family, another command, another version
        assert!(parse(&v2_header(1, 0x11, &[1, 2, 3])).await.is_err());
        assert!(parse(&v2_header(2, 0x11, &body)).await.is_err());
        let mut v3 = v2_header(1, 0x11, &body);
        v3[12] = 0x31;
        assert!(parse(&v3).await.is_err());
        // cut short; longer than allowed (refused before its bytes are read)
        let whole = v2_header(1, 0x11, &body);
        assert!(parse(&whole[..whole.len() - 1]).await.is_err());
        assert!(parse(&whole[..10]).await.is_err());
        let mut huge = V2_SIGNATURE.to_vec();
        huge.extend([0x21, 0x11, 0xff, 0xff]);
        let e = parse(&huge).await.unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
    }

    fn ip_bytes(s: &str) -> Vec<u8> {
        s.parse::<Ipv6Addr>().unwrap().octets().to_vec()
    }

    #[tokio::test]
    async fn version_1() {
        let h = parse(b"PROXY TCP4 192.0.2.7 198.51.100.1 40000 70\r\n/dir/\r\n")
            .await
            .unwrap();
        assert_eq!(h.client, Some("192.0.2.7:40000".parse().unwrap()));
        assert_eq!(h.rest, b"/dir/\r\n");
        let h = parse(b"PROXY TCP6 2001:db8::7 2001:db8::1 1234 70\r\n")
            .await
            .unwrap();
        assert_eq!(h.client, Some("[2001:db8::7]:1234".parse().unwrap()));
        let h = parse(b"PROXY UNKNOWN\r\n/").await.unwrap();
        assert_eq!((h.client, h.rest), (None, b"/".to_vec()));
        for bad in [
            &b"PROXY TCP4 2001:db8::7 192.0.2.1 1 70\r\n"[..],
            b"PROXY TCP4 192.0.2.7 198.51.100.1 99999 70\r\n",
            b"PROXY TCP4 192.0.2.7\r\n",
            b"PROXY UDP4 192.0.2.7 198.51.100.1 1 70\r\n",
            b"PROXY TCP4 192.0.2.7 198.51.100.1 40000 70",
            b"PING\r\n",
        ] {
            assert!(
                parse(bad).await.is_err(),
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
        // no CRLF within the limit
        let mut long = b"PROXY UNKNOWN ".to_vec();
        long.extend([b'x'; 200]);
        long.extend(b"\r\n");
        assert_eq!(
            parse(&long).await.unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[tokio::test]
    async fn no_header() {
        for req in [&b"/\r\n"[..], b"\r\n", b"", b"GET / HTTP/1.0\r\n\r\n"] {
            assert!(parse(req).await.is_err());
        }
    }
}
