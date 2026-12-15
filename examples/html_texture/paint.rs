//! Pipe CSS-pixel events to an isolated layout process. Never block the render
//! loop on Chromium after the initial paint. Keep at most one paint in flight.
use serde_json::Value;
use std::io::{self, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;
type Frame = io::Result<(u32, u32, Vec<u8>)>;

pub struct Painter {
    child: Child,
    tx: Option<Sender<Vec<u8>>>,
    rx: Receiver<Frame>,
    busy: bool,
    events: Vec<Value>,
}

fn read_png(stream: &mut impl Read) -> Frame {
    let mut size = [0u8; 4];
    stream.read_exact(&mut size)?;
    let len = u32::from_le_bytes(size) as usize;
    if len > 8 << 20 {
        return Err(io::Error::other("oversized HTML paint"));
    }
    let mut png = vec![0; len];
    stream.read_exact(&mut png)?;
    let mut reader = png::Decoder::new(io::Cursor::new(png))
        .read_info()
        .map_err(io::Error::other)?;
    let (w, h) = reader.info().size();
    if w == 0 || w > 1024 || h == 0 || h > 1200 || reader.info().bit_depth != png::BitDepth::Eight {
        return Err(io::Error::other("invalid HTML texture dimensions or depth"));
    }
    let mut rgba = vec![0; (4 * w * h) as usize];
    let out = reader.next_frame(&mut rgba).map_err(io::Error::other)?;
    match out.color_type {
        png::ColorType::Rgb => {
            for i in (0..(w * h) as usize).rev() {
                rgba.copy_within(3 * i..3 * i + 3, 4 * i);
                rgba[4 * i + 3] = 255;
            }
        }
        png::ColorType::Rgba => (),
        _ => return Err(io::Error::other("HTML paint must be RGB or RGBA")),
    }
    Ok((w, h, rgba))
}
impl Painter {
    pub fn start() -> io::Result<Self> {
        let mut child = Command::new("node")
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tools/html-texture.mjs"
            ))
            .arg(three_rs::testing::three_js_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut input = child.stdin.take().unwrap();
        let mut output = child.stdout.take().unwrap();
        let (tx, requests) = mpsc::channel::<Vec<u8>>();
        let (frames, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for data in requests {
                let result = input.write_all(&data).and_then(|_| read_png(&mut output));
                let failed = result.is_err();
                if frames.send(result).is_err() || failed {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            tx: Some(tx),
            rx,
            busy: false,
            events: Vec::new(),
        })
    }
    pub fn queue(&mut self, event: Value) {
        if event[0] == "hover" && self.events.last().is_some_and(|e| e[0] == "hover") {
            self.events.pop();
        }
        if self.events.len() < 512 {
            self.events.push(event);
        }
    }
    fn request(&mut self, time: f64) -> io::Result<()> {
        let mut bytes = serde_json::to_vec(&serde_json::json!({"time":time,"events":self.events}))?;
        bytes.push(b'\n');
        self.tx
            .as_ref()
            .unwrap()
            .send(bytes)
            .map_err(|_| io::Error::other("HTML painter exited"))?;
        self.events.clear();
        self.busy = true;
        Ok(())
    }
    fn wait(&mut self) -> Frame {
        self.busy = false;
        self.rx
            .recv_timeout(Duration::from_secs(25))
            .map_err(io::Error::other)?
    }
    pub fn paint(&mut self, time: f64) -> Frame {
        if self.busy {
            self.wait()?;
        }
        self.request(time)?;
        self.wait()
    }
    pub fn next(&mut self, time: f64) -> io::Result<Option<Vec<u8>>> {
        let frame = if self.busy {
            match self.rx.try_recv() {
                Ok(frame) => Some(frame?.2),
                Err(mpsc::TryRecvError::Empty) => return Ok(None),
                Err(e) => return Err(io::Error::other(e)),
            }
        } else {
            None
        };
        self.request(time)?;
        Ok(frame)
    }
}
impl Drop for Painter {
    fn drop(&mut self) {
        // Closing stdin lets the helper close its private browser cleanly.
        self.tx.take();
        for _ in 0..100 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
