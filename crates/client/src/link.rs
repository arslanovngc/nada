//! One RFCOMM connection to the buds: send frames, receive frames.

use anyhow::{anyhow, bail, Context, Result};
use bluer::{rfcomm, Address};
use nada_protocol::{hex, Frame, FrameReader};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

pub struct Link {
    stream: rfcomm::Stream,
    reader: FrameReader,
    buf: Vec<u8>,
    op: u8,
    /// Print every frame sent and received to stderr.
    pub verbose: bool,
}

impl Link {
    pub async fn connect(addr: Address, channel: u8) -> Result<Self> {
        let stream = rfcomm::Stream::connect(rfcomm::SocketAddr::new(addr, channel))
            .await
            .with_context(|| format!("RFCOMM connect to {addr} channel {channel} failed"))?;
        Ok(Self::from_stream(stream))
    }

    /// Connect through BlueZ by the control service UUID: BlueZ looks up
    /// the RFCOMM channel in the buds' SDP record, so this works whatever
    /// channel a model uses.
    pub async fn connect_service(session: &bluer::Session, device: &bluer::Device) -> Result<Self> {
        use futures::StreamExt;
        let uuid: bluer::Uuid = nada_protocol::SERVICE_UUID.parse().expect("valid UUID");
        let profile = rfcomm::Profile {
            uuid,
            role: Some(rfcomm::Role::Client),
            require_authentication: Some(false),
            require_authorization: Some(false),
            auto_connect: Some(false),
            ..Default::default()
        };
        let mut handle = session.register_profile(profile).await.context("registering the control profile")?;
        let addr = device.address();
        let wait = async {
            while let Some(req) = handle.next().await {
                if req.device() == addr {
                    return req.accept().context("accepting the control connection");
                }
                req.reject(rfcomm::ReqError::Rejected);
            }
            Err(anyhow!("the control profile went away"))
        };
        let (conn, stream) = tokio::join!(device.connect_profile(&uuid), wait);
        conn.context("connecting the control service")?;
        Ok(Self::from_stream(stream?))
    }

    fn from_stream(stream: rfcomm::Stream) -> Self {
        Self { stream, reader: FrameReader::default(), buf: vec![0; 2048], op: 0, verbose: false }
    }

    /// Next operation id. 0 is skipped: the buds use it for notifications.
    pub fn next_op(&mut self) -> u8 {
        self.op = self.op.wrapping_add(1).max(1);
        self.op
    }

    pub async fn send(&mut self, frame: &Frame) -> Result<()> {
        let bytes = frame.encode()?;
        if self.verbose {
            eprintln!("tx   {}", hex(&bytes));
        }
        // Right after connect the socket can report ENOTCONN for a moment
        // while the RFCOMM link finishes setting up; retry briefly.
        for attempt in 0..=20 {
            match self.stream.write_all(&bytes).await {
                Ok(()) => {
                    if self.verbose && attempt > 0 {
                        eprintln!("(link ready after {} ms)", attempt * 50);
                    }
                    return Ok(());
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotConnected && attempt < 20 => {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                Err(e) => return Err(e).context("sending to the buds"),
            }
        }
        unreachable!()
    }

    /// Wait for the next complete, valid frame. Cancel-safe: the only await
    /// point is the socket read, so it can be used inside `tokio::select!`.
    pub async fn recv(&mut self) -> Result<Frame> {
        loop {
            while let Some(f) = self.reader.next_frame() {
                match f {
                    Ok(f) => return Ok(f),
                    Err(e) if self.verbose => eprintln!("bad frame: {e}"),
                    Err(_) => {}
                }
            }
            let n = self.stream.read(&mut self.buf).await.context("reading from the buds")?;
            if n == 0 {
                bail!("the buds closed the connection");
            }
            if self.verbose {
                eprintln!("rx   {}", hex(&self.buf[..n]));
            }
            self.reader.push(&self.buf[..n]);
        }
    }

    /// Send `frame` (its op id is replaced) and wait for the matching reply.
    /// Other frames that arrive meanwhile are passed to `other`.
    pub async fn request(&mut self, mut frame: Frame, timeout: Duration, mut other: impl FnMut(&Frame)) -> Result<Frame> {
        frame.op_id = self.next_op();
        self.send(&frame).await?;
        let want = nada_protocol::reply_id(frame.command);
        tokio::time::timeout(timeout, async {
            loop {
                let f = self.recv().await?;
                if f.command == want && f.op_id == frame.op_id {
                    return Ok(f);
                }
                other(&f);
            }
        })
        .await
        .map_err(|_| anyhow!("no reply within {} s", timeout.as_secs_f32()))?
    }
}
