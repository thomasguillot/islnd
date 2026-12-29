use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use url::{Host, Url};

// The tests put their own here, to try public addresses without leaving the Mac.
pub(crate) trait Net: Send + 'static {
    fn resolve(&self, url: &Url) -> Vec<SocketAddr>;

    /// Where to connect for an address that has been checked.
    fn route(&self, address: SocketAddr) -> SocketAddr;

    fn may_be_plain(&self, url: &Url, asked_local: bool) -> bool;
}

pub(crate) struct SystemNet;

impl Net for SystemNet {
    fn resolve(&self, url: &Url) -> Vec<SocketAddr> {
        url.socket_addrs(|| None).unwrap_or_default()
    }

    fn route(&self, address: SocketAddr) -> SocketAddr {
        address
    }

    fn may_be_plain(&self, url: &Url, asked_local: bool) -> bool {
        asked_local && is_local(url)
    }
}

/// Whether the address itself says that it is on this Mac or its network.
pub(crate) fn is_local(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => {
            let name = name.strip_suffix('.').unwrap_or(name);
            name == "localhost" || name.ends_with(".test")
        }
        Some(Host::Ipv4(ip)) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        Some(Host::Ipv6(ip)) => {
            ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local()
        }
        None => false,
    }
}

pub(crate) fn is_public(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            let reserved = matches!(
                (a, b, c),
                (0 | 10 | 127 | 224.., _, _)
                    | (100, 64..128, _)
                    | (169, 254, _)
                    | (172, 16..32, _)
                    | (192, 0, 0 | 2)
                    | (192, 88, 99)
                    | (192, 168, _)
                    | (198, 18 | 19, _)
                    | (198, 51, 100)
                    | (203, 0, 113)
            );
            !reserved
        }
        IpAddr::V6(ip) => match ip.segments() {
            // How an IPv4 address looks on a network that only has IPv6.
            [0x64, 0xff9b, 0, 0, 0, 0, high, low] => {
                let [a, b] = high.to_be_bytes();
                let [c, d] = low.to_be_bytes();
                is_public(Ipv4Addr::new(a, b, c, d).into())
            }
            // Teredo, documentation and 6to4 can all stand for something else.
            [0x2001, 0 | 0xdb8, ..] | [0x2002, ..] => false,
            [first, ..] => first & 0xe000 == 0x2000,
        },
    }
}
