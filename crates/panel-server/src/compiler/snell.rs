use serde_json::{json, Value};

use crate::db::models::InboundRow;

pub fn compile_snell_config(inbounds: &[&InboundRow]) -> Option<Value> {
    let first = inbounds.first()?;
    let psk = first
        .settings
        .get("psk")
        .and_then(|v| v.as_str())
        .unwrap_or("panel-probe-snell-psk");
    let ipv6 = first
        .settings
        .get("ipv6")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let obfs = first
        .settings
        .get("obfs")
        .and_then(|v| v.as_str())
        .unwrap_or("off");

    let conf = format!(
        "[snell-server]\nlisten = :::{}\npsk = {}\nipv6 = {}\nobfs = {}\n",
        first.listen_port, psk, ipv6, obfs
    );
    Some(json!({
        "inbound_id": first.id,
        "listen_port": first.listen_port,
        "conf": conf
    }))
}
