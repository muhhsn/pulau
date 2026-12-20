//! Passive monitor of desktop notifications on the session bus.
//! Plasma still shows its own popup; Pulau only mirrors what it sees.

use std::collections::HashMap;

use futures_util::StreamExt;
use zbus::{Connection, MessageStream, OwnedVariant};

use crate::model::{Event, Notice};

type NotifyArgs = (String, u32, String, String, String, Vec<String>, HashMap<String, OwnedVariant>, i32);

pub async fn run(tx: async_channel::Sender<Event>) -> anyhow::Result<()> {
    // A monitor connection can no longer send calls, so it gets its own connection.
    let conn = Connection::session().await?;
    let monitoring = zbus::fdo::MonitoringProxy::new(&conn).await?;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::MethodCall)
        .interface("org.freedesktop.Notifications")
        .member("Notify")
        .build()?;
    monitoring.become_monitor(&[rule], 0).await?;

    let mut stream = MessageStream::from(&conn);
    while let Some(msg) = stream.next().await {
        let Ok(msg) = msg else { continue };
        if msg.header().member().map(|m| m.as_str()) != Some("Notify") {
            continue;
        }
        let Ok((app, _id, _icon, summary, body, _actions, _hints, _timeout)) =
            msg.body().deserialize::<NotifyArgs>()
        else {
            continue;
        };
        if summary.is_empty() && body.is_empty() {
            continue;
        }
        let n = Notice { app, summary, body };
        if tx.send(Event::Notice(n)).await.is_err() {
            break;
        }
    }
    Ok(())
}
