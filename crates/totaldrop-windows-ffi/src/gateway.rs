// SPDX-FileCopyrightText: 2026 The TotalDrop Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Windows default IPv4 gateway discovery for UPnP / NAT-PMP / PCP port mapping
//! (`FS-1`).
//!
//! Uses `GetIpForwardTable` directly from `iphlpapi.dll` on Windows so we do
//! not need to alter `Cargo.lock` or introduce `unsafe` into `totaldrop-core`.

use std::net::{Ipv4Addr, SocketAddr};

/// Standard NAT-PMP / PCP UDP server port expected by `totaldrop_core::portmap::Gateway::At`.
pub(crate) const PORTMAP_SERVER_PORT: u16 = 5351;

/// Returns `true` when `ip` is a plausible unicast LAN router address.
#[cfg(any(windows, test))]
const fn is_routable_gateway_ipv4(ip: Ipv4Addr) -> bool {
    !ip.is_unspecified()
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_multicast()
        && !ip.is_broadcast()
}

/// Selects the lowest-metric default IPv4 route (`dest == 0 && mask == 0`) with
/// a valid unicast `next_hop` encoded in network byte order (`u32::to_ne_bytes`).
#[cfg(any(windows, test))]
pub(crate) fn select_default_ipv4_gateway(rows: &[(u32, u32, u32, u32)]) -> Option<Ipv4Addr> {
    rows.iter()
        .filter(|(dest, mask, _, _)| *dest == 0 && *mask == 0)
        .filter_map(|(_, _, next_hop, metric)| {
            let ip = Ipv4Addr::from(next_hop.to_ne_bytes());
            is_routable_gateway_ipv4(ip).then_some((*metric, ip))
        })
        .min_by_key(|(metric, _)| *metric)
        .map(|(_, ip)| ip)
}

#[cfg(any(windows, test))]
const HEADER_BYTES: usize = 4;
#[cfg(any(windows, test))]
const ROW_WORDS: usize = 14;
#[cfg(any(windows, test))]
const ROW_BYTES: usize = ROW_WORDS * 4; // 56 bytes (`MIB_IPFORWARDROW`)

/// Parses a `MIB_IPFORWARDTABLE` stored in aligned `u32` words into
/// `(dwForwardDest, dwForwardMask, dwForwardNextHop, dwForwardMetric1)` tuples.
#[cfg(any(windows, test))]
pub(crate) fn parse_ip_forward_table_words(
    words: &[u32],
    filled_len: usize,
) -> Option<Vec<(u32, u32, u32, u32)>> {
    let max_bytes = words.len().checked_mul(4)?;
    if filled_len < HEADER_BYTES || filled_len > max_bytes {
        return None;
    }
    let count = usize::try_from(*words.first()?).ok()?;
    let table_bytes = count.checked_mul(ROW_BYTES)?.checked_add(HEADER_BYTES)?;
    if table_bytes > filled_len {
        return None;
    }
    let mut rows = Vec::with_capacity(count);
    for idx in 0..count {
        let base = 1usize.checked_add(idx.checked_mul(ROW_WORDS)?)?;
        let end = base.checked_add(ROW_WORDS)?;
        let row = words.get(base..end)?;
        rows.push((
            *row.first()?, // dwForwardDest (offset 0)
            *row.get(1)?,  // dwForwardMask (offset 4)
            *row.get(3)?,  // dwForwardNextHop (offset 12)
            *row.get(9)?,  // dwForwardMetric1 (offset 36)
        ));
    }
    Some(rows)
}

#[cfg(windows)]
pub(crate) fn discover_windows_default_ipv4_gateway() -> Option<Ipv4Addr> {
    const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
    const NO_ERROR: u32 = 0;
    const MAX_TABLE_BYTES: usize = 16 * 1024 * 1024;

    #[link(name = "iphlpapi")]
    unsafe extern "system" {
        fn GetIpForwardTable(p_ip_forward_table: *mut u8, pdw_size: *mut u32, b_order: i32) -> u32;
    }

    let mut size: u32 = 0;
    // SAFETY: Null table pointer queries the required buffer size into `size`.
    let probe = unsafe { GetIpForwardTable(core::ptr::null_mut(), &mut size, 0) };
    if probe != ERROR_INSUFFICIENT_BUFFER && probe != NO_ERROR {
        return None;
    }

    for _ in 0..3 {
        let alloc_len = usize::try_from(size).ok()?;
        if alloc_len < HEADER_BYTES || alloc_len > MAX_TABLE_BYTES {
            return None;
        }
        // Allocate aligned u32 storage matching `MIB_IPFORWARDTABLE` alignment.
        let word_count = alloc_len.div_ceil(core::mem::size_of::<u32>());
        let mut words = vec![0u32; word_count];
        let mut out_size = u32::try_from(words.len().checked_mul(4)?).ok()?;
        // SAFETY: `words` is a live writable aligned buffer of length `out_size` bytes.
        let rc = unsafe { GetIpForwardTable(words.as_mut_ptr().cast::<u8>(), &mut out_size, 0) };
        if rc == ERROR_INSUFFICIENT_BUFFER {
            size = out_size;
            continue;
        }
        if rc != NO_ERROR {
            return None;
        }
        let filled_len = usize::try_from(out_size).ok()?;
        let rows = parse_ip_forward_table_words(&words, filled_len)?;
        return select_default_ipv4_gateway(&rows);
    }
    None
}

#[cfg(not(windows))]
pub(crate) const fn discover_windows_default_ipv4_gateway() -> Option<Ipv4Addr> {
    None
}

/// Overrides `paths.gateway` with the discovered Windows default IPv4 gateway
/// when direct port mapping is enabled (`!privacy_relay_only`).
pub(crate) fn apply_windows_gateway(
    paths: &mut totaldrop_core::PathOptions,
    privacy_relay_only: bool,
) {
    if !privacy_relay_only && let Some(gw) = discover_windows_default_ipv4_gateway() {
        paths.gateway =
            totaldrop_core::portmap::Gateway::At(SocketAddr::from((gw, PORTMAP_SERVER_PORT)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn be_ip(octets: [u8; 4]) -> u32 {
        u32::from_ne_bytes(octets)
    }

    #[test]
    fn selects_lowest_metric_valid_default_gateway() {
        let rows = [
            // Non-default route ignored even with lower metric.
            (
                be_ip([10, 0, 0, 0]),
                be_ip([255, 0, 0, 0]),
                be_ip([10, 0, 0, 1]),
                1,
            ),
            // Invalid next-hops ignored.
            (0, 0, be_ip([0, 0, 0, 0]), 5),
            (0, 0, be_ip([127, 0, 0, 1]), 5),
            (0, 0, be_ip([169, 254, 1, 1]), 5),
            (0, 0, be_ip([224, 0, 0, 1]), 5),
            (0, 0, be_ip([255, 255, 255, 255]), 5),
            // Two valid default routes: lower metric wins.
            (0, 0, be_ip([192, 168, 10, 1]), 35),
            (0, 0, be_ip([192, 168, 1, 1]), 20),
        ];
        assert_eq!(
            select_default_ipv4_gateway(&rows),
            Some(Ipv4Addr::new(192, 168, 1, 1))
        );
    }

    #[test]
    fn returns_none_without_valid_default_route() {
        let rows = [
            (
                be_ip([192, 168, 1, 0]),
                be_ip([255, 255, 255, 0]),
                be_ip([192, 168, 1, 1]),
                10,
            ),
            (0, 0, be_ip([0, 0, 0, 0]), 1),
        ];
        assert_eq!(select_default_ipv4_gateway(&rows), None);
        assert_eq!(select_default_ipv4_gateway(&[]), None);
    }

    #[test]
    fn parses_valid_multi_row_ip_forward_table_words() {
        let mut words = vec![2u32]; // dwNumEntries = 2
        // Row 0: default route via 192.168.1.1 metric 35
        let mut row0 = [0u32; ROW_WORDS];
        row0[3] = be_ip([192, 168, 1, 1]);
        row0[9] = 35;
        words.extend_from_slice(&row0);
        // Row 1: default route via 10.0.0.1 metric 10
        let mut row1 = [0u32; ROW_WORDS];
        row1[3] = be_ip([10, 0, 0, 1]);
        row1[9] = 10;
        words.extend_from_slice(&row1);

        let filled_len = HEADER_BYTES + 2 * ROW_BYTES;
        let parsed = parse_ip_forward_table_words(&words, filled_len);
        assert_eq!(
            parsed,
            Some(vec![
                (0, 0, be_ip([192, 168, 1, 1]), 35),
                (0, 0, be_ip([10, 0, 0, 1]), 10),
            ])
        );
        let rows = parsed.unwrap_or_default();
        assert_eq!(
            select_default_ipv4_gateway(&rows),
            Some(Ipv4Addr::new(10, 0, 0, 1))
        );
    }

    #[test]
    fn rejects_truncated_or_overflowing_ip_forward_table_words() {
        // Empty buffer / short filled_len.
        assert_eq!(parse_ip_forward_table_words(&[], 0), None);
        assert_eq!(parse_ip_forward_table_words(&[0u32], 3), None);
        // Claims 1 row, but filled_len is too short.
        let mut one_row = vec![1u32];
        one_row.extend_from_slice(&[0u32; ROW_WORDS]);
        assert_eq!(
            parse_ip_forward_table_words(&one_row, HEADER_BYTES + ROW_BYTES - 1),
            None
        );
        // filled_len exceeds words byte length.
        assert_eq!(parse_ip_forward_table_words(&[0u32], 8), None);
        // Overflowing entry count.
        assert_eq!(parse_ip_forward_table_words(&[u32::MAX, 0, 0, 0], 16), None);
    }
}
