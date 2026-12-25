//! Qterm's XIM adapter. GPUI uses one current input context on its UI thread.
//! A server may own the whole preedit and only send the final Commit. Sequence
//! ResetIc on the same XIM connection before forwarding the new pane's keys.
use core::cell::Cell;
use xim_parser::{CommitData, ForwardEventFlag, Request};

std::thread_local! {
    static GENERATION: Cell<u64> = const { Cell::new(0) };
    static CONNECTED: Cell<usize> = const { Cell::new(0) };
}

/// Mark the end of a logical text field on the current GPUI thread. The
/// caller should refresh the caret even when its coordinates did not change.
/// Returns false for non-XIM paths (Wayland, unconnected X11 or plain keys).
pub fn invalidate_focus() -> bool {
    if CONNECTED.get() == 0 {
        return false;
    }
    GENERATION.set(GENERATION.get().wrapping_add(1));
    true
}

#[derive(Default)]
pub struct Focus {
    _ui_thread: core::marker::PhantomData<std::rc::Rc<()>>,
    method: Option<u16>,
    current: Option<(u16, u16)>,
    generation: u64,
    pending: usize,
}

impl Drop for Focus {
    fn drop(&mut self) {
        if self.current.is_some() {
            let _ = CONNECTED.try_with(|count| count.set(count.get().saturating_sub(1)));
        }
    }
}

impl Focus {
    /// GPUI can paint the caret or process FocusIn before XIM has finished
    /// negotiating the method. Sending its placeholder IDs then can tear down
    /// the connection. The normal handshake creates the first IC itself.
    pub fn can_send(&self, request: &Request) -> bool {
        match *request {
            Request::CreateIc {
                input_method_id, ..
            } => self.method == Some(input_method_id),
            Request::SetIcValues {
                input_method_id,
                input_context_id,
                ..
            }
            | Request::ResetIc {
                input_method_id,
                input_context_id,
            }
            | Request::SetIcFocus {
                input_method_id,
                input_context_id,
            }
            | Request::UnsetIcFocus {
                input_method_id,
                input_context_id,
            }
            | Request::DestroyIc {
                input_method_id,
                input_context_id,
            } => self.current == Some((input_method_id, input_context_id)),
            _ => true,
        }
    }

    /// GPUI creates another IC for each X11 FocusIn and retains only the new
    /// ID. Release the old server-side context once its replacement exists.
    pub fn replaced_by(&self, reply: &Request) -> Option<Request> {
        let Request::CreateIcReply {
            input_method_id,
            input_context_id,
        } = *reply
        else {
            return None;
        };
        let (im, ic) = self.current?;
        (im == input_method_id && ic != input_context_id).then_some(Request::DestroyIc {
            input_method_id: im,
            input_context_id: ic,
        })
    }

    pub fn before(&self, request: &Request) -> Option<Request> {
        let (im, ic) = self.current?;
        if self.generation == GENERATION.get() {
            return None;
        }
        match request {
            Request::SetIcValues { .. } | Request::ForwardEvent { .. } => Some(Request::ResetIc {
                input_method_id: im,
                input_context_id: ic,
            }),
            _ => None,
        }
    }

    pub fn sent(&mut self, request: &Request) {
        if let Request::ResetIc {
            input_method_id,
            input_context_id,
        } = *request
            && self.current == Some((input_method_id, input_context_id))
        {
            self.generation = GENERATION.get();
            self.pending = self.pending.saturating_add(1);
        }
    }

    pub fn receive(&mut self, request: &Request) -> bool {
        match *request {
            Request::EncodingNegotiationReply {
                input_method_id, ..
            } => {
                self.method = Some(input_method_id);
                true
            }
            Request::CreateIcReply {
                input_method_id,
                input_context_id,
            } => {
                if self.current.is_none() {
                    CONNECTED.set(CONNECTED.get() + 1);
                }
                self.current = Some((input_method_id, input_context_id));
                self.generation = GENERATION.get();
                self.pending = 0;
                true
            }
            Request::ResetIcReply {
                input_method_id,
                input_context_id,
                ..
            } => {
                if self.current == Some((input_method_id, input_context_id)) {
                    self.pending = self.pending.saturating_sub(1);
                }
                // A reset reply may contain private text from the old field.
                false
            }
            Request::Commit {
                input_method_id,
                input_context_id,
                ..
            }
            | Request::ForwardEvent {
                input_method_id,
                input_context_id,
                ..
            }
            | Request::PreeditDraw {
                input_method_id,
                input_context_id,
                ..
            } => {
                self.current == Some((input_method_id, input_context_id))
                    && self.generation == GENERATION.get()
                    && self.pending == 0
            }
            _ => true,
        }
    }
}

/// A dropped synchronous event still needs its protocol acknowledgement.
pub fn acknowledge(request: &Request) -> Option<Request> {
    let (im, ic) = match *request {
        Request::ForwardEvent {
            input_method_id,
            input_context_id,
            flag,
            ..
        } if flag.contains(ForwardEventFlag::SYNCHRONOUS) => (input_method_id, input_context_id),
        Request::Commit {
            input_method_id,
            input_context_id,
            data:
                CommitData::Chars {
                    syncronous: true, ..
                }
                | CommitData::Keysym {
                    syncronous: true, ..
                }
                | CommitData::Both {
                    syncronous: true, ..
                },
        } => (input_method_id, input_context_id),
        _ => return None,
    };
    Some(Request::SyncReply {
        input_method_id: im,
        input_context_id: ic,
    })
}

#[cfg(test)]
mod tests;
