use bytes::Bytes;
use http_body::{Body, Frame};
use pin_project_lite::pin_project;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use tokio::sync::oneshot;

pub const SNIFF_LIMIT: usize = 256;

#[derive(Clone, Default)]
pub struct SniffBuffer {
    inner: Arc<Mutex<Vec<u8>>>,
}

impl SniffBuffer {
    pub fn snapshot(&self) -> Vec<u8> {
        self.inner.lock().unwrap().clone()
    }

    fn push(&self, chunk: &[u8]) {
        let mut buf = self.inner.lock().unwrap();
        if buf.len() >= SNIFF_LIMIT {
            return;
        }
        let remaining = SNIFF_LIMIT - buf.len();
        buf.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
    }
}

struct CompleteNotify {
    tx: Mutex<Option<oneshot::Sender<SniffBuffer>>>,
    buffer: SniffBuffer,
}

impl CompleteNotify {
    fn signal(&self) {
        if let Some(tx) = self.tx.lock().unwrap().take() {
            let _ = tx.send(self.buffer.clone());
        }
    }
}

impl Drop for CompleteNotify {
    fn drop(&mut self) {
        self.signal();
    }
}

pin_project! {
    pub struct BodySniffer<B> {
        #[pin]
        inner: B,
        buffer: SniffBuffer,
        complete: Arc<CompleteNotify>,
    }
}

impl<B> BodySniffer<B> {
    pub fn new(inner: B) -> (Self, oneshot::Receiver<SniffBuffer>) {
        let (tx, rx) = oneshot::channel();
        let buffer = SniffBuffer::default();
        let complete = Arc::new(CompleteNotify {
            tx: Mutex::new(Some(tx)),
            buffer: buffer.clone(),
        });
        (
            Self {
                inner,
                buffer,
                complete,
            },
            rx,
        )
    }
}

impl<B> Body for BodySniffer<B>
where
    B: Body<Data = Bytes>,
{
    type Data = Bytes;
    type Error = B::Error;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let mut this = self.project();

        match this.inner.as_mut().poll_frame(cx) {
            Poll::Ready(Some(Ok(frame))) => {
                if let Some(data) = frame.data_ref() {
                    this.buffer.push(data);
                }
                Poll::Ready(Some(Ok(frame)))
            }
            Poll::Ready(Some(Err(e))) => Poll::Ready(Some(Err(e))),
            Poll::Ready(None) => {
                this.complete.signal();
                Poll::Ready(None)
            }
            Poll::Pending => Poll::Pending,
        }
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> http_body::SizeHint {
        self.inner.size_hint()
    }
}
