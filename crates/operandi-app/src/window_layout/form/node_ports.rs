//! NG-178c: what Add Node Port In / Out on a channel's menu (Properties,
//! the Channels list) map, and the line they run. The app says why an
//! entry is greyed (`rigging/node_port_menu.rs`).

use operandi_core::animation::ChannelKey;

/// The two entries, in menu order: label, and whether it maps an input.
pub(crate) const ENTRIES: [(&str, bool); 2] =
    [("Add Node Port In", true), ("Add Node Port Out", false)];

/// The item and channel a menu on a row holding `keys` maps: one item's
/// channel, or a composed group (`pos`) when the row holds its parts
/// (NG-17d). `None` for rows a node can't map (a shader layer's settings).
pub(crate) fn port_target(keys: &[ChannelKey]) -> Option<(u64, String)> {
    let first = keys.first()?;
    if first.layer_id().is_some() {
        return None;
    }
    let mine: Vec<&ChannelKey> = keys.iter().filter(|k| k.item == first.item).collect();
    if mine.len() == 1 {
        return Some((first.item, first.channel.clone()));
    }
    let group = |k: &ChannelKey| k.channel.split_once('.').map(|(g, _)| g.to_owned());
    let g = group(first)?;
    mine.iter()
        .all(|k| group(k).as_deref() == Some(g.as_str()))
        .then_some((first.item, g))
}

/// The `operandi.graph.map` line an entry runs.
pub(crate) fn map_line(item: u64, channel: &str, input: bool) -> String {
    let side = if input { "input" } else { "output" };
    format!("operandi.graph.map node:item:{item} channel:{channel} as:{side}")
}

/// The line an entry runs for `keys`, if a node can map them.
pub(crate) fn node_port_line(keys: &[ChannelKey], input: bool) -> Option<String> {
    port_target(keys).map(|(item, channel)| map_line(item, &channel, input))
}
