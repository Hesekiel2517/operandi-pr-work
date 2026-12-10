//! Bounded, nonblocking routing for several views sharing one worker.
use operandi_kit_api::fixture::{Request, Response, Target};
use operandi_kit_api::identity::{RequestStamp, Sequence};
use operandi_kit_worker::{Event, Worker};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

const MAX_CALLBACKS: usize = 32;
const CALLBACK_DEADLINE: Duration = Duration::from_millis(250);

#[derive(Clone, Default)]
pub(super) struct CallbackHost(Arc<Mutex<Queue>>);

#[derive(Clone)]
pub(crate) struct CallbackPort(Weak<Mutex<Queue>>);

struct Call {
    request: Request,
    expires: Instant,
    canceled: bool,
}

#[derive(Default)]
struct Queue {
    sequence: u64,
    wire_sequence: u64,
    waiting: VecDeque<Call>,
    in_flight: Option<Call>,
    replies: VecDeque<(RequestStamp, Target, Result<Response, String>)>,
}

impl CallbackHost {
    pub(super) fn port(&self) -> CallbackPort {
        CallbackPort(Arc::downgrade(&self.0))
    }

    pub(super) fn poll(&self, worker: &mut Worker) -> Result<bool, String> {
        let mut queue = self
            .0
            .lock()
            .map_err(|_| "Kit callback queue is unavailable")?;
        if let Some(call) = queue.in_flight.as_ref() {
            match worker
                .poll(Some(call.request.basis))
                .map_err(|e| e.to_string())?
            {
                Some(Event::Reply(mut reply)) => {
                    let call = queue
                        .in_flight
                        .take()
                        .expect("polled an in-flight callback");
                    if !call.canceled {
                        reply.stamp = call.request.stamp;
                        queue
                            .replies
                            .push_back((reply.stamp, call.request.target, Ok(*reply)));
                    }
                }
                Some(_) => return Err("Unexpected kit callback response".into()),
                None => return Ok(true),
            }
        } else {
            worker.poll_idle().map_err(|e| e.to_string())?;
        }
        while let Some(call) = queue.waiting.pop_front() {
            let remaining = call.expires.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                if !call.canceled {
                    queue.replies.push_back((
                        call.request.stamp,
                        call.request.target,
                        Err("Kit callback expired before dispatch".into()),
                    ));
                }
                continue;
            }
            // Gesture adapters may allocate several sequences before their
            // next input is queued. Transport order gets its own monotonic stamp.
            queue.wire_sequence = queue
                .wire_sequence
                .checked_add(1)
                .ok_or("Kit transport sequence exhausted")?;
            let mut request = call.request.clone();
            request.stamp.sequence = Sequence(queue.wire_sequence);
            worker
                .submit(request, remaining)
                .map_err(|e| e.to_string())?;
            queue.in_flight = Some(call);
            return Ok(true);
        }
        Ok(!queue.replies.is_empty())
    }
}

impl CallbackPort {
    pub(super) fn is_active(&self) -> bool {
        self.0.strong_count() > 0
    }

    fn with_queue<T>(&self, f: impl FnOnce(&mut Queue) -> Result<T, String>) -> Result<T, String> {
        let queue = self.0.upgrade().ok_or("Kit worker is off")?;
        let mut queue = queue
            .lock()
            .map_err(|_| "Kit callback queue is unavailable")?;
        f(&mut queue)
    }

    pub(crate) fn sequence(&self) -> Result<Sequence, String> {
        self.with_queue(|queue| {
            queue.sequence = queue
                .sequence
                .checked_add(1)
                .ok_or("Kit callback sequence exhausted")?;
            Ok(Sequence(queue.sequence))
        })
    }

    pub(crate) fn send(&self, request: Request) -> Result<(), String> {
        self.enqueue(request, true)
    }

    pub(super) fn notify(&self, request: Request) {
        let _ = self.enqueue(request, false);
    }

    fn enqueue(&self, request: Request, expects_reply: bool) -> Result<(), String> {
        self.with_queue(|queue| {
            if queue.waiting.len() + queue.replies.len() + usize::from(queue.in_flight.is_some())
                >= MAX_CALLBACKS
            {
                return Err("Kit callback queue is full".into());
            }
            queue.waiting.push_back(Call {
                request,
                expires: Instant::now() + CALLBACK_DEADLINE,
                canceled: !expects_reply,
            });
            Ok(())
        })
    }

    pub(crate) fn reply(&self, stamp: RequestStamp) -> Result<Option<Response>, String> {
        self.with_queue(|queue| {
            let result = queue
                .replies
                .iter()
                .position(|(candidate, _, _)| *candidate == stamp)
                .and_then(|index| queue.replies.remove(index));
            result.map(|(_, _, response)| response).transpose()
        })
    }

    pub(crate) fn cancel(&self, target: &Target) {
        let _ = self.with_queue(|queue| {
            queue.waiting.retain(|call| &call.request.target != target);
            queue.replies.retain(|(_, pending, _)| pending != target);
            if let Some(call) = queue.in_flight.as_mut()
                && &call.request.target == target
            {
                call.canceled = true;
            }
            Ok(())
        });
    }
}
