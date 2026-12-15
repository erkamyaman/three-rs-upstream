//! Viewer options. Parse these before creating a window or selecting an adapter.

use std::collections::BTreeSet;

use super::Which;

const HELP: &str = "Run a three-rs example in a window or render it offscreen.

Usage: viewer [EXAMPLE | INDEX] [OPTIONS]
       viewer --list

Use the full name, omit webgpu_, or pass a 1-based index. The default is
depth_texture. Use [ and ] to cycle through scenes with available assets.
Press Esc to quit the window.
Set THREE_JS_DIR to a three.js checkout for scenes that load assets.

  -h, --help         Show this help
      --list         List examples without starting the GPU
      --width W      Set canvas width (default 800)
      --height H     Set canvas height (default 500)
      --headless     Render without a window
      --screenshot P Save the last frame as a PNG (implies --headless)

With --headless or --screenshot
      --frames N     Render N frames (default 1) per scene or pinned time
      --time T       Pin the clock at T seconds
      --times T,U    Start fresh at each time (frame.png becomes frame_T.png)
      --orbit DX DY  Drag by this many pixels using OrbitControls
      --pan DX DY    Pan by this many pixels using OrbitControls
      --zoom N       Zoom by N wheel notches using OrbitControls

With a running clock, also expect a performance strip under target/e2e
and a second .present.png for the window presentation when saving a PNG.

Try without a three.js checkout
  viewer shadowmap --time 0 --screenshot frame.png
  viewer shadowmap --headless --frames 40";

pub(super) struct Options {
    pub which: Which,
    pub size: (u32, u32),
    pub frames: u32,
    pub shot: Option<String>,
    pub headless: bool,
    pub orbit: (f64, f64),
    pub zoom: f64,
    pub pan: (f64, f64),
    // Preserve each label as typed for the output filename.
    pub pinned: Vec<(String, f64)>,
    pub series: bool,
}

fn number(flag: &str, value: &str) -> Result<f64, String> {
    value
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("{flag} needs a finite number, got {value:?}"))
}

fn positive(flag: &str, value: &str) -> Result<u32, String> {
    value
        .parse::<u32>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| format!("{flag} needs a positive integer, got {value:?}"))
}

pub(super) fn parse() -> Result<Option<Options>, String> {
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| {
            arg.into_string()
                .map_err(|arg| format!("expected a UTF-8 argument, got {arg:?}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if args
        .iter()
        .any(|arg| matches!(arg.as_str(), "-h" | "--help"))
    {
        println!("{HELP}");
        return Ok(None);
    }
    if args == ["--list"] {
        println!("{}", Which::list());
        return Ok(None);
    }

    let mut which = None;
    let mut size = (800, 500);
    let mut frames = 1;
    let mut shot = None;
    let mut headless = false;
    let mut orbit = (0.0, 0.0);
    let mut zoom = 0.0;
    let mut pan = (0.0, 0.0);
    let mut pinned = vec![];
    let mut series = false;
    let mut seen = BTreeSet::new();
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        if arg.starts_with("--") && !seen.insert(arg) {
            return Err(format!("supply {arg} only once"));
        }
        let mut next = || {
            args.next()
                .filter(|s| !s.is_empty() && !s.starts_with("--"))
                .ok_or_else(|| format!("missing value for {arg}"))
        };
        match arg {
            "--list" => return Err("use --list on its own".into()),
            "--headless" => headless = true,
            "--screenshot" => {
                let path = next()?;
                if std::path::Path::new(path).is_dir() || path.ends_with(std::path::is_separator) {
                    return Err(format!(
                        "--screenshot needs a file path, got directory {path:?}"
                    ));
                }
                shot = Some(path.to_owned());
                headless = true;
            }
            "--width" | "--height" => {
                let n = positive(arg, next()?)?;
                let max = wgpu::Limits::default().max_texture_dimension_2d;
                if n > max {
                    return Err(format!("{arg} exceeds the texture size limit of {max}"));
                }
                if arg == "--width" {
                    size.0 = n;
                } else {
                    size.1 = n;
                }
            }
            "--frames" => frames = positive(arg, next()?)?,
            "--orbit" => orbit = (number(arg, next()?)?, number(arg, next()?)?),
            "--pan" => pan = (number(arg, next()?)?, number(arg, next()?)?),
            "--zoom" => {
                zoom = number(arg, next()?)?;
                if !(zoom * 120.0).is_finite() {
                    return Err("--zoom is too large for a wheel event".into());
                }
            }
            "--time" | "--times" => {
                if !pinned.is_empty() {
                    return Err("choose either --time or --times".into());
                }
                series = arg == "--times";
                let value = next()?;
                if !series && value.contains(',') {
                    return Err("use --times for a comma-separated list of seconds".into());
                }
                let mut labels = BTreeSet::new();
                for label in value.split(',').map(str::trim) {
                    let time = number(arg, label)?;
                    if !(time * 1000.0).is_finite() {
                        return Err(format!("{arg} is too large to express in milliseconds"));
                    }
                    if !labels.insert(label.to_ascii_lowercase()) {
                        return Err(format!(
                            "duplicate --times label {label:?} would overwrite a frame"
                        ));
                    }
                    pinned.push((label.to_owned(), time));
                }
            }
            _ if arg.starts_with('-') => return Err(format!("unknown option {arg:?}")),
            _ if which.is_some() => {
                return Err(format!("expected one example, got extra argument {arg:?}"))
            }
            _ => {
                which = Some(
                    Which::parse(arg)
                        .ok_or_else(|| format!("unknown example {arg:?}. Try viewer --list"))?,
                )
            }
        }
    }
    if !headless {
        for flag in [
            "--frames", "--time", "--times", "--orbit", "--pan", "--zoom",
        ] {
            if seen.contains(flag) {
                return Err(format!("{flag} requires --headless or --screenshot"));
            }
        }
    }
    Ok(Some(Options {
        which: which.unwrap_or(Which::ALL[0]),
        size,
        frames,
        shot,
        headless,
        orbit,
        zoom,
        pan,
        pinned,
        series,
    }))
}
