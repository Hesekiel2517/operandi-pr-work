use crate::protocol::{self, Message};
use operandi_kit_api::fixture::{Reply, Request, Response, Target};
use std::io::{self, Read, Write};

/// Serve callbacks sequentially. Initialise the runtime before advertising readiness.
pub fn serve<F>(
    input: impl Read,
    output: impl Write,
    initialize: impl FnOnce() -> Result<F, String>,
) -> io::Result<()>
where
    F: FnMut(Request) -> Result<Reply, String>,
{
    serve_bulk(input, output, || {
        let mut callback = initialize()?;
        Ok(move |request, bytes: Vec<u8>| {
            if !bytes.is_empty() {
                return Err("This callback does not accept bulk input".into());
            }
            callback(request).map(|reply| (reply, Vec::new()))
        })
    })
}

/// Each callback receives one owned packet and may return another. The packet
/// layout is declared by the callback and validated by its owning adapter.
pub fn serve_bulk<F>(
    mut input: impl Read,
    mut output: impl Write,
    initialize: impl FnOnce() -> Result<F, String>,
) -> io::Result<()>
where
    F: FnMut(Request, Vec<u8>) -> Result<(Reply, Vec<u8>), String>,
{
    let mut callback = match initialize() {
        Ok(callback) => callback,
        Err(reason) => return protocol::write(&mut output, &Message::Failed(reason)),
    };
    protocol::write(&mut output, &Message::Ready)?;
    while let Some(request) = protocol::read::<Request>(&mut input)? {
        let stamp = request.stamp;
        let input_packet = protocol::read_bulk(&mut input)?;
        match callback(request, input_packet) {
            Ok((body, packet)) if packet.len() <= protocol::MAX_BULK_BYTES => {
                protocol::write(
                    &mut output,
                    &Message::Reply(Box::new(Response { stamp, body })),
                )?;
                protocol::write_bulk(&mut output, &packet)?;
            }
            Ok(_) => protocol::write(
                &mut output,
                &Message::Failed("Kit bulk reply is too large".into()),
            )?,
            Err(reason) => protocol::write(&mut output, &Message::Failed(reason))?,
        }
    }
    Ok(())
}

/// A built-in callback for Lane A's transport fixture.
pub fn echo(request: Request) -> Result<Reply, String> {
    if !matches!(request.target, Target::Echo) {
        return Err("The echo fixture only accepts echo requests".into());
    }
    Ok(Reply::Echo { value: request })
}
