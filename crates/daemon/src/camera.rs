//! Intruder photo: one webcam frame after too many wrong tries.
//! Saved only in Lockdot's local data folder.

pub fn capture_async(app: Option<String>) {
    std::thread::spawn(move || {
        let dir = lockdot_core::paths::intruder_dir();
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let file = dir.join(format!("{}.jpg", chrono::Local::now().format("%Y%m%d-%H%M%S")));
        match capture(&file) {
            Ok(()) => {
                lockdot_core::audit::log("intruder", app.as_deref(), Some(&file.to_string_lossy()));
                // Keep the newest 50 photos.
                if let Ok(rd) = std::fs::read_dir(&dir) {
                    let mut files: Vec<_> = rd.flatten().map(|e| e.path()).collect();
                    files.sort();
                    let n = files.len();
                    for f in files.into_iter().take(n.saturating_sub(50)) {
                        let _ = std::fs::remove_file(f);
                    }
                }
            }
            Err(e) => lockdot_core::audit::log("intruder", app.as_deref(), Some(&format!("no photo: {e}"))),
        }
    });
}

#[cfg(target_os = "linux")]
fn capture(file: &std::path::Path) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let dev = (0..4).map(|i| format!("/dev/video{i}")).find(|d| std::path::Path::new(d).exists())
        .ok_or("no webcam found")?;
    let out = file.to_string_lossy().to_string();
    let attempts: Vec<(&str, Vec<String>)> = vec![
        ("ffmpeg", vec!["-loglevel".into(), "quiet".into(), "-f".into(), "v4l2".into(), "-i".into(), dev.clone(),
            "-frames:v".into(), "1".into(), "-y".into(), out.clone()]),
        ("fswebcam", vec!["-q".into(), "-d".into(), dev.clone(), "--no-banner".into(), "-r".into(), "640x480".into(), out.clone()]),
    ];
    for (prog, args) in attempts {
        let ok = Command::new(prog).args(&args).stdout(Stdio::null()).stderr(Stdio::null())
            .status().map(|s| s.success()).unwrap_or(false);
        if ok && file.exists() {
            return Ok(());
        }
    }
    Err("install ffmpeg or fswebcam for intruder photos".into())
}

#[cfg(any(windows, target_os = "macos"))]
fn capture(file: &std::path::Path) -> Result<(), String> {
    use nokhwa::Camera;
    use nokhwa::pixel_format::RgbFormat;
    use nokhwa::utils::{CameraIndex, RequestedFormat, RequestedFormatType};
    let fmt = RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestResolution);
    let mut cam = Camera::new(CameraIndex::Index(0), fmt).map_err(|e| e.to_string())?;
    cam.open_stream().map_err(|e| e.to_string())?;
    // Skip a few frames so exposure settles.
    let mut frame = cam.frame().map_err(|e| e.to_string())?;
    for _ in 0..5 {
        if let Ok(f) = cam.frame() {
            frame = f;
        }
    }
    let img = frame.decode_image::<RgbFormat>().map_err(|e| e.to_string())?;
    let _ = cam.stop_stream();
    image::DynamicImage::ImageRgb8(
        image::RgbImage::from_raw(img.width(), img.height(), img.into_raw()).ok_or("bad frame")?,
    )
    .save(file)
    .map_err(|e| e.to_string())
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
fn capture(_: &std::path::Path) -> Result<(), String> {
    Err("not supported".into())
}
