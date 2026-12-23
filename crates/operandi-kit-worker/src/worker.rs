use crate::pages::{PageRange, PageRead, Pages};
use crate::protocol::{self, Message};
use operandi_kit_api::fixture::{EvaluationKind, Reply, Request, Response, Target};
use operandi_kit_api::identity::{KitGeneration, RequestStamp, Sequence, SnapshotBasis};
use std::fmt;
use std::io;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

static GENERATION: AtomicU64 = AtomicU64::new(1);

#[derive(Debug)]
pub enum WorkerError {
    Io(io::Error),
    Timeout,
    Disconnected,
    Protocol(&'static str),
    Callback(String),
    Busy,
    BulkQuota,
    Stale,
}

impl fmt::Display for WorkerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::Timeout => f.write_str("Worker timed out"),
            Self::Disconnected => f.write_str("Worker closed its connection"),
            Self::Protocol(error) => f.write_str(error),
            Self::Callback(error) => write!(f, "{error}"),
            Self::BulkQuota => f.write_str("Worker transfer exceeds its bulk quota"),
            Self::Busy => f.write_str("Worker already has an operation in flight"),
            Self::Stale => f.write_str("Request is stale or belongs to another document or worker"),
        }
    }
}

impl std::error::Error for WorkerError {}

#[derive(Debug)]
pub enum Event {
    Ready,
    Reply(Box<Response>),
    BulkReply(Box<Response>, PageRange),
}

struct InFlight {
    request: Request,
    deadline: Instant,
}

struct Packet {
    request: Request,
    page: Option<PageRead>,
}

type ResponsePacket = (Message, Option<Arc<[u8]>>);
type Incoming = (Instant, Result<Option<ResponsePacket>, io::Error>);

/// Bounds all retained transfers within a single enabled generation.
const RETAINED_BYTES: usize = 2 * protocol::MAX_BULK_BYTES;

/// One process and one callback in flight. Poll on the host's event loop;
/// pipe reads, writes and process reaping happen on background threads.
pub struct Worker {
    child: Option<Child>,
    resources: Option<Box<dyn Send>>,
    outgoing: SyncSender<Packet>,
    incoming: Receiver<Incoming>,
    generation: KitGeneration,
    last_sequence: Option<Sequence>,
    starting: Option<Instant>,
    pending: Option<InFlight>,
    pages: Pages,
}

impl Worker {
    pub fn spawn(command: &mut Command, startup_timeout: Duration) -> Result<Self, WorkerError> {
        let deadline = deadline(startup_timeout)?;
        let generation = GENERATION
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map(KitGeneration)
            .map_err(|_| WorkerError::Protocol("Worker generations exhausted"))?;
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(WorkerError::Io)?;
        let mut input = child.stdin.take().expect("piped worker input");
        let mut output = child.stdout.take().expect("piped worker output");
        let (outgoing, outgoing_rx) = mpsc::sync_channel::<Packet>(1);
        let (incoming_tx, incoming) = mpsc::sync_channel(1);
        let worker = Self {
            child: Some(child),
            resources: None,
            outgoing,
            incoming,
            generation,
            last_sequence: None,
            starting: Some(deadline),
            pending: None,
            pages: Pages::new(generation, RETAINED_BYTES),
        };
        thread::Builder::new()
            .name("kit worker input".into())
            .spawn(move || {
                while let Ok(packet) = outgoing_rx.recv() {
                    let bulk = packet.page.as_ref().map_or(&[][..], AsRef::as_ref);
                    if protocol::write(&mut input, &packet.request)
                        .and_then(|()| protocol::write_bulk(&mut input, bulk))
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .map_err(WorkerError::Io)?;
        thread::Builder::new()
            .name("kit worker output".into())
            .spawn(move || {
                loop {
                    let result = read_response(&mut output);
                    let closed = !matches!(result, Ok(Some(_)));
                    if incoming_tx.send((Instant::now(), result)).is_err() || closed {
                        break;
                    }
                }
            })
            .map_err(WorkerError::Io)?;
        Ok(worker)
    }

    pub fn generation(&self) -> KitGeneration {
        self.generation
    }

    pub fn pages(&mut self) -> &mut Pages {
        &mut self.pages
    }

    pub fn submit(&mut self, request: Request, timeout: Duration) -> Result<(), WorkerError> {
        self.submit_bulk(request, None, timeout)
    }

    pub fn submit_bulk(
        &mut self,
        request: Request,
        page: Option<PageRange>,
        timeout: Duration,
    ) -> Result<(), WorkerError> {
        if self.child.is_none() {
            return Err(WorkerError::Disconnected);
        }
        if self.starting.is_some() || self.pending.is_some() {
            return Err(WorkerError::Busy);
        }
        let RequestStamp {
            generation,
            sequence,
            document,
        } = request.stamp;
        if generation != self.generation
            || document != request.basis.document
            || self.last_sequence.is_some_and(|last| sequence <= last)
        {
            return Err(WorkerError::Stale);
        }
        let deadline = deadline(timeout)?;
        let page = page
            .map(|range| self.pages.read(range).ok_or(WorkerError::Stale))
            .transpose()?;
        if page
            .as_ref()
            .is_some_and(|page| page.as_ref().len() > protocol::MAX_BULK_BYTES)
        {
            return Err(WorkerError::BulkQuota);
        }
        self.outgoing
            .try_send(Packet {
                request: request.clone(),
                page,
            })
            .map_err(|error| match error {
                mpsc::TrySendError::Full(_) => WorkerError::Busy,
                mpsc::TrySendError::Disconnected(_) => WorkerError::Disconnected,
            })?;
        self.last_sequence = Some(sequence);
        self.pending = Some(InFlight { request, deadline });
        Ok(())
    }

    /// Monitor an idle connection without consuming a callback owner's reply.
    pub fn poll_idle(&mut self) -> Result<(), WorkerError> {
        if self.starting.is_none() && self.pending.is_none() {
            self.poll(None)?;
        }
        Ok(())
    }

    /// Only the caller knows which snapshot is still current. Pass a current
    /// basis to accept a reply, or None when its document no longer exists.
    pub fn poll(&mut self, current: Option<SnapshotBasis>) -> Result<Option<Event>, WorkerError> {
        let result = self.poll_inner(current);
        if result.is_err() {
            self.stop();
        }
        result
    }

    fn poll_inner(&mut self, current: Option<SnapshotBasis>) -> Result<Option<Event>, WorkerError> {
        if self.child.is_none() {
            return Err(WorkerError::Disconnected);
        }
        let deadline = self
            .starting
            .or(self.pending.as_ref().map(|work| work.deadline));
        let (received, message) = match self.incoming.try_recv() {
            Ok(message) => message,
            Err(TryRecvError::Empty) if deadline.is_some_and(|end| Instant::now() >= end) => {
                return Err(WorkerError::Timeout);
            }
            Err(TryRecvError::Empty) => return Ok(None),
            Err(TryRecvError::Disconnected) => return Err(WorkerError::Disconnected),
        };
        if deadline.is_some_and(|end| received >= end) {
            return Err(WorkerError::Timeout);
        }
        let (message, packet) = message
            .map_err(WorkerError::Io)?
            .ok_or(WorkerError::Disconnected)?;
        match message {
            Message::Ready if self.starting.take().is_some() => Ok(Some(Event::Ready)),
            Message::Reply(reply) => {
                let work = self
                    .pending
                    .take()
                    .ok_or(WorkerError::Protocol("Unsolicited reply"))?;
                validate_reply(&work.request, &reply)?;
                if current != Some(work.request.basis) {
                    return Ok(None);
                }
                let Some(packet) = packet else {
                    return Ok(Some(Event::Reply(reply)));
                };
                let page = self
                    .pages
                    .publish_owned(packet)
                    .ok_or(WorkerError::BulkQuota)?;
                Ok(Some(Event::BulkReply(reply, page)))
            }
            Message::Failed(error) => Err(WorkerError::Callback(error)),
            Message::Ready => Err(WorkerError::Protocol("Unexpected worker readiness message")),
        }
    }

    /// Hold the private runtime environment until the worker has exited.
    pub fn keep_alive(&mut self, resource: impl Send + 'static) {
        self.resources = Some(Box::new(resource));
    }

    pub fn stop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        let _ = child.kill();
        // Keep the event loop free of the wait after termination.
        let resources = self.resources.take();
        thread::spawn(move || {
            let _ = child.wait();
            drop(resources);
        });
        self.pending = None;
        self.starting = None;
        self.pages.revoke();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
    }
}

fn deadline(timeout: Duration) -> Result<Instant, WorkerError> {
    Instant::now()
        .checked_add(timeout)
        .ok_or(WorkerError::Protocol("Invalid worker deadline"))
}

fn validate_reply(request: &Request, reply: &Response) -> Result<(), WorkerError> {
    if reply.stamp != request.stamp {
        return Err(WorkerError::Protocol("Reply stamp does not match request"));
    }
    let correct = match (&request.target, &reply.body) {
        (Target::Evaluate { kind, .. }, Reply::Evaluated { basis, .. }) => {
            *kind != EvaluationKind::ItemDraw
                && *basis == request.basis
                && matches!(
                    request.input,
                    operandi_kit_api::interaction::Input::Evaluate { .. }
                )
        }
        (
            Target::Evaluate {
                kind: EvaluationKind::ItemDraw,
                ..
            },
            Reply::Drawn { basis, .. },
        ) => {
            *basis == request.basis
                && matches!(
                    request.input,
                    operandi_kit_api::interaction::Input::Evaluate { .. }
                )
        }
        (Target::Echo, Reply::Echo { value }) => value == request,
        (Target::Observe, Reply::Observed) => matches!(
            request.input,
            operandi_kit_api::interaction::Input::Events { .. }
        ),
        (Target::Tool { .. }, Reply::Tool { edit, .. })
        | (Target::Widget { .. }, Reply::Widget { edit, .. }) => {
            edit.as_ref().is_none_or(|edit| edit.basis == request.basis)
        }
        _ => false,
    };
    if !correct {
        return Err(WorkerError::Protocol(
            "Reply does not match callback or snapshot",
        ));
    }
    Ok(())
}

fn read_response(reader: &mut impl std::io::Read) -> io::Result<Option<ResponsePacket>> {
    let Some(message) = protocol::read(reader)? else {
        return Ok(None);
    };
    let bytes = if matches!(message, Message::Reply(_)) {
        let bytes = protocol::read_bulk(reader)?;
        (!bytes.is_empty()).then(|| Arc::from(bytes))
    } else {
        None
    };
    Ok(Some((message, bytes)))
}
