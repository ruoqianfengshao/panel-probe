use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

use crate::db::models::{InboundRow, UserRow};
use shared_proto::kernel_user_tag;

/// Compiles Mieru (`mita`) server JSON config from enabled mieru inbounds & authorized users.
pub fn compile_mieru_config(
    inbounds: &[&InboundRow],
    inbound_users: &HashMap<String, Vec<&UserRow>>,
) -> Option<Value> {
    if inbounds.is_empty() {
        return None;
    }

    let mut port_bindings = Vec::new();
    let mut user_map: BTreeMap<String, Value> = BTreeMap::new();
    let mut mtu: i64 = 1400;
    let mut multiplexing = "MULTIPLEXING_LOW".to_string();

    for inb in inbounds {
        let s = &inb.settings;
        let transport = s
            .get("transport")
            .and_then(|v| v.as_str())
            .unwrap_or("TCP")
            .to_ascii_uppercase();
        if let Some(m) = s.get("mtu").and_then(|v| v.as_i64()) {
            mtu = m;
        }
        if let Some(mux) = s.get("multiplexing").and_then(|v| v.as_str()) {
            multiplexing = mux.to_string();
        }
        port_bindings.push(json!({
            "port": inb.listen_port,
            "protocol": transport
        }));
        if let Some(users) = inbound_users.get(&inb.id) {
            for u in users {
                let tag = kernel_user_tag(&u.id);
                user_map.entry(tag.clone()).or_insert_with(|| {
                    json!({
                        "name": tag,
                        "password": u.proxy_password
                    })
                });
            }
        }
    }

    Some(json!({
        "portBindings": port_bindings,
        "users": user_map.into_values().collect::<Vec<_>>(),
        "advancedSettings": {
            "noCheckUpdate": true
        },
        "loggingLevel": "INFO",
        "mtu": mtu,
        "multiplexing": {
            "level": multiplexing
        }
    }))
}
