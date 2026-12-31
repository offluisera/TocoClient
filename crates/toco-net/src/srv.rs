//! `_minecraft._tcp.<host>` DNS SRV record resolution with fallback to port `25565`.

use std::net::IpAddr;

use hickory_resolver::Resolver;
use hickory_resolver::proto::rr::RData;

use crate::ServerAddress;

/// Resolves a Minecraft server address, consulting `_minecraft._tcp.<host>` SRV records
/// when no explicit port was supplied and the host is a non-local domain name.
pub async fn resolve_server_endpoint(addr: &ServerAddress) -> (String, u16) {
    if addr.explicit_port
        || addr.host.eq_ignore_ascii_case("localhost")
        || addr.host.parse::<IpAddr>().is_ok()
    {
        return (addr.host.clone(), addr.port);
    }

    let Ok(builder) = Resolver::builder_tokio() else {
        return (addr.host.clone(), addr.port);
    };
    let Ok(resolver) = builder.build() else {
        return (addr.host.clone(), addr.port);
    };
    let query = format!("_minecraft._tcp.{}.", addr.host.trim_end_matches('.'));

    let Ok(lookup) = resolver.srv_lookup(query).await else {
        return (addr.host.clone(), addr.port);
    };

    if let Some(best) = lookup
        .answers()
        .iter()
        .filter_map(|rec| match &rec.data {
            RData::SRV(srv) => Some(srv),
            _ => None,
        })
        .min_by_key(|srv| (srv.priority, std::cmp::Reverse(srv.weight)))
    {
        let target = best.target.to_utf8();
        let clean_host = target.trim_end_matches('.').to_string();
        if !clean_host.is_empty() && best.port != 0 {
            return (clean_host, best.port);
        }
    }

    (addr.host.clone(), addr.port)
}
