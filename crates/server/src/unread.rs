//! Answers that nobody reads.

use std::future::Future;
use std::io::{self, ErrorKind, IoSlice};
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::time::{Sleep, sleep};

/// The most that is handed over in one write. Windows takes a single write of any
/// size into its own memory: a long answer in one piece would never wait there, and
/// nobody would notice that it is not read.
const PIECE: usize = 64 * 1024;

/// A connection that fails once there was no room for more for a while. hyper has
/// no such limit: whoever asks for something long and never reads it would hold the
/// connection and the answer for as long as they like.
pub struct Impatient<S> {
    stream: S,
    patience: Duration,
    /// Runs only while something waits to be taken.
    waiting: Option<Pin<Box<Sleep>>>,
}

impl<S> Impatient<S> {
    pub fn new(stream: S, patience: Duration) -> Self {
        Self {
            stream,
            patience,
            waiting: None,
        }
    }

    /// Passes on what the stream said, or that it took too long.
    fn within_patience<T>(
        &mut self,
        context: &mut Context<'_>,
        said: Poll<io::Result<T>>,
    ) -> Poll<io::Result<T>> {
        if said.is_ready() {
            self.waiting = None;
            return said;
        }
        let patience = self.patience;
        let waiting = self
            .waiting
            .get_or_insert_with(|| Box::pin(sleep(patience)));
        waiting
            .as_mut()
            .poll(context)
            .map(|()| Err(ErrorKind::TimedOut.into()))
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Impatient<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        into: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(context, into)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Impatient<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let piece = &bytes[..bytes.len().min(PIECE)];
        let said = Pin::new(&mut self.stream).poll_write(context, piece);
        self.within_patience(context, said)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        parts: &[IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        if parts.iter().map(|part| part.len()).sum::<usize>() > PIECE {
            // One part is enough: whoever writes comes back with the others.
            let first = parts.iter().find(|part| !part.is_empty());
            return self.poll_write(context, first.map_or(&[], |part| part));
        }
        let said = Pin::new(&mut self.stream).poll_write_vectored(context, parts);
        self.within_patience(context, said)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        let said = Pin::new(&mut self.stream).poll_flush(context);
        self.within_patience(context, said)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        let said = Pin::new(&mut self.stream).poll_shutdown(context);
        self.within_patience(context, said)
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};
    use tokio::time::{Instant, timeout};

    use super::*;

    const PATIENCE: Duration = Duration::from_secs(30);
    const LONG: Duration = Duration::from_secs(3600);

    #[tokio::test(start_paused = true)]
    async fn an_answer_that_nobody_reads_ends_the_connection() {
        let (_client, server) = duplex(100);
        let mut server = Impatient::new(server, PATIENCE);
        let start = Instant::now();

        let written = timeout(LONG, server.write_all(&[7; 1000])).await;

        let error = written.expect("it waits for ever").unwrap_err();
        assert_eq!(error.kind(), ErrorKind::TimedOut);
        assert_eq!(start.elapsed().as_secs(), 30);
    }

    /// Slow is fine, as long as there is room for more in time.
    #[tokio::test(start_paused = true)]
    async fn an_answer_that_is_read_slowly_arrives_whole() {
        let (mut client, server) = duplex(100);
        let mut server = Impatient::new(server, PATIENCE);
        let reads = tokio::spawn(async move {
            let mut received = 0;
            while received < 1000 {
                sleep(PATIENCE - Duration::from_secs(1)).await;
                received += client.read(&mut [0; 100]).await.unwrap();
            }
            client
        });

        server.write_all(&[7; 1000]).await.unwrap();

        // Between two answers, nothing is to be taken, and no time counts.
        let mut client = reads.await.unwrap();
        sleep(LONG).await;
        server.write_all(&[7; 50]).await.unwrap();
        assert_eq!(client.read(&mut [0; 100]).await.unwrap(), 50);
    }

    /// Like a socket on Windows: takes all it is offered, however much that is.
    #[derive(Default)]
    struct TakesAll {
        taken: Vec<u8>,
        most_at_once: usize,
    }

    impl AsyncWrite for TakesAll {
        fn poll_write(
            self: Pin<&mut Self>,
            context: &mut Context<'_>,
            bytes: &[u8],
        ) -> Poll<io::Result<usize>> {
            self.poll_write_vectored(context, &[IoSlice::new(bytes)])
        }

        fn poll_write_vectored(
            mut self: Pin<&mut Self>,
            _: &mut Context<'_>,
            parts: &[IoSlice<'_>],
        ) -> Poll<io::Result<usize>> {
            let offered: Vec<u8> = parts.iter().flat_map(|part| part.iter().copied()).collect();
            self.most_at_once = self.most_at_once.max(offered.len());
            self.taken.extend(&offered);
            Poll::Ready(Ok(offered.len()))
        }

        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }

        fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }
    }

    /// More than a few pieces, and no two pieces are the same.
    fn long_answer() -> Vec<u8> {
        (0..PIECE as u32).flat_map(u32::to_be_bytes).collect()
    }

    #[tokio::test]
    async fn a_long_answer_is_handed_over_in_pieces() {
        let mut server = Impatient::new(TakesAll::default(), PATIENCE);

        server.write_all(&long_answer()).await.unwrap();

        assert_eq!(server.stream.most_at_once, PIECE);
        assert!(server.stream.taken == long_answer());
    }

    #[tokio::test]
    async fn a_long_answer_in_parts_is_handed_over_in_pieces() {
        let mut server = Impatient::new(TakesAll::default(), PATIENCE);
        let answer = long_answer();
        let whole = [b"head", &answer[..], b"", b"tail"];
        let mut parts = whole.map(IoSlice::new);
        let mut left = &mut parts[..];

        while !left.is_empty() {
            let written = server.write_vectored(left).await.unwrap();
            assert_ne!(written, 0);
            IoSlice::advance_slices(&mut left, written);
        }

        assert_eq!(server.stream.most_at_once, PIECE);
        assert!(server.stream.taken == whole.concat());
    }
}
