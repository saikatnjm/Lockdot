//! One JPEG frame from a Linux webcam through V4L2 (the kernel's video API),
//! so intruder photos need no ffmpeg or fswebcam. Takes the camera's own
//! MJPEG frames when it offers them, otherwise encodes YUYV frames.

use std::ffi::c_void;
use std::mem::size_of;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::{Duration, Instant};

const CAP_VIDEO_CAPTURE: u32 = 0x1;
const CAP_STREAMING: u32 = 0x0400_0000;
const CAP_DEVICE_CAPS: u32 = 0x8000_0000;
const BUF_TYPE_VIDEO_CAPTURE: u32 = 1;
const MEMORY_MMAP: u32 = 1;
const MJPEG: u32 = fourcc(b"MJPG");
const YUYV: u32 = fourcc(b"YUYV");
/// Frames to throw away first, so exposure and white balance settle.
const WARMUP_FRAMES: u32 = 8;

const fn fourcc(c: &[u8; 4]) -> u32 {
    c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16 | (c[3] as u32) << 24
}

#[repr(C)]
struct Capability {
    driver: [u8; 16],
    card: [u8; 32],
    bus_info: [u8; 32],
    version: u32,
    capabilities: u32,
    device_caps: u32,
    reserved: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PixFormat {
    width: u32,
    height: u32,
    pixelformat: u32,
    field: u32,
    bytesperline: u32,
    sizeimage: u32,
    colorspace: u32,
    priv_: u32,
    flags: u32,
    ycbcr_enc: u32,
    quantization: u32,
    xfer_func: u32,
}

/// `struct v4l2_format`: the union is 200 bytes and pointer-aligned.
#[repr(C)]
union FormatUnion {
    pix: PixFormat,
    raw: [u8; 200],
    _align: [*mut c_void; 0],
}

#[repr(C)]
struct Format {
    type_: u32,
    fmt: FormatUnion,
}

#[repr(C)]
struct RequestBuffers {
    count: u32,
    type_: u32,
    memory: u32,
    capabilities: u32,
    flags: u8,
    reserved: [u8; 3],
}

#[repr(C)]
struct Timecode {
    type_: u32,
    flags: u32,
    frames: u8,
    seconds: u8,
    minutes: u8,
    hours: u8,
    userbits: [u8; 4],
}

#[repr(C)]
struct Buffer {
    index: u32,
    type_: u32,
    bytesused: u32,
    flags: u32,
    field: u32,
    timestamp: libc::timeval,
    timecode: Timecode,
    sequence: u32,
    memory: u32,
    m: libc::c_ulong, // union { offset; userptr; planes; fd }: offset is what MMAP uses
    length: u32,
    reserved2: u32,
    request_fd: u32,
}

// The kernel's _IOR/_IOW/_IOWR encoding, sized from the structs above.
const fn ioc(dir: libc::c_ulong, nr: libc::c_ulong, size: usize) -> libc::c_ulong {
    (dir << 30) | ((size as libc::c_ulong) << 16) | ((b'V' as libc::c_ulong) << 8) | nr
}
const W: libc::c_ulong = 1;
const R: libc::c_ulong = 2;
const QUERYCAP: libc::c_ulong = ioc(R, 0, size_of::<Capability>());
const S_FMT: libc::c_ulong = ioc(R | W, 5, size_of::<Format>());
const REQBUFS: libc::c_ulong = ioc(R | W, 8, size_of::<RequestBuffers>());
const QUERYBUF: libc::c_ulong = ioc(R | W, 9, size_of::<Buffer>());
const QBUF: libc::c_ulong = ioc(R | W, 15, size_of::<Buffer>());
const DQBUF: libc::c_ulong = ioc(R | W, 17, size_of::<Buffer>());
const STREAMON: libc::c_ulong = ioc(W, 18, size_of::<libc::c_int>());
const STREAMOFF: libc::c_ulong = ioc(W, 19, size_of::<libc::c_int>());

fn zeroed<T>() -> T {
    // SAFETY: only used for the plain-data V4L2 structs above, for which all-zero is valid.
    unsafe { std::mem::zeroed() }
}

fn xioctl<T>(fd: &OwnedFd, req: libc::c_ulong, arg: &mut T) -> std::io::Result<()> {
    loop {
        // SAFETY: `arg` is the struct this request expects (its size is encoded in `req`).
        let r = unsafe { libc::ioctl(fd.as_raw_fd(), req as _, arg as *mut T as *mut c_void) };
        if r != -1 {
            return Ok(());
        }
        let e = std::io::Error::last_os_error();
        if e.kind() != std::io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
}

/// The first /dev/videoN that can capture frames (others are often metadata nodes).
fn open_camera() -> Result<OwnedFd, String> {
    let mut busy = false;
    let mut denied = false;
    let mut any = false;
    for i in 0..10 {
        let path = std::ffi::CString::new(format!("/dev/video{i}")).unwrap();
        // SAFETY: plain open(2) of a NUL-terminated path.
        let raw = unsafe { libc::open(path.as_ptr(), libc::O_RDWR | libc::O_NONBLOCK | libc::O_CLOEXEC) };
        if raw < 0 {
            match std::io::Error::last_os_error().raw_os_error() {
                Some(libc::EACCES) | Some(libc::EPERM) => denied = true,
                Some(libc::EBUSY) => busy = true,
                Some(libc::ENOENT) => continue,
                _ => {}
            }
            any = true;
            continue;
        }
        any = true;
        // SAFETY: `raw` is a file descriptor we just opened and now own.
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        let mut cap: Capability = zeroed();
        if xioctl(&fd, QUERYCAP, &mut cap).is_err() {
            continue;
        }
        let caps = if cap.capabilities & CAP_DEVICE_CAPS != 0 { cap.device_caps } else { cap.capabilities };
        if caps & CAP_VIDEO_CAPTURE != 0 && caps & CAP_STREAMING != 0 {
            return Ok(fd);
        }
    }
    Err(if !any {
        "no webcam found".into()
    } else if denied {
        "no permission to use the webcam".into()
    } else if busy {
        "the webcam is in use by another app".into()
    } else {
        "no webcam that can take photos".into()
    })
}

/// Ask for `fourcc` at 640x480; returns the format the driver actually chose.
fn set_format(fd: &OwnedFd, fourcc: u32) -> Option<PixFormat> {
    let mut f: Format = zeroed();
    f.type_ = BUF_TYPE_VIDEO_CAPTURE;
    // Writing a union field is safe; reading one back below is not.
    f.fmt.pix = PixFormat { width: 640, height: 480, pixelformat: fourcc, ..zeroed() };
    xioctl(fd, S_FMT, &mut f).ok()?;
    // SAFETY: the kernel filled in `pix` for a capture format.
    let pix = unsafe { f.fmt.pix };
    (pix.pixelformat == fourcc).then_some(pix)
}

struct Mapped {
    ptr: *mut c_void,
    len: usize,
}

impl Drop for Mapped {
    fn drop(&mut self) {
        // SAFETY: `ptr`/`len` came from a successful mmap and are unmapped once.
        unsafe { libc::munmap(self.ptr, self.len) };
    }
}

/// Stops streaming and frees the driver's buffers, whatever path we leave by.
struct Streaming<'a>(&'a OwnedFd);

impl Drop for Streaming<'_> {
    fn drop(&mut self) {
        let mut t = BUF_TYPE_VIDEO_CAPTURE as libc::c_int;
        let _ = xioctl(self.0, STREAMOFF, &mut t);
    }
}

fn grab(fd: &OwnedFd) -> Result<(PixFormat, Vec<u8>), String> {
    let pix = set_format(fd, MJPEG)
        .or_else(|| set_format(fd, YUYV))
        .ok_or("the webcam offers no supported picture format")?;

    let mut req: RequestBuffers = zeroed();
    req.count = 2;
    req.type_ = BUF_TYPE_VIDEO_CAPTURE;
    req.memory = MEMORY_MMAP;
    xioctl(fd, REQBUFS, &mut req).map_err(|e| format!("webcam buffers: {e}"))?;
    if req.count == 0 {
        return Err("webcam gave no buffers".into());
    }

    let mut maps = Vec::new();
    for i in 0..req.count {
        let mut b: Buffer = zeroed();
        b.type_ = BUF_TYPE_VIDEO_CAPTURE;
        b.memory = MEMORY_MMAP;
        b.index = i;
        xioctl(fd, QUERYBUF, &mut b).map_err(|e| format!("webcam buffer: {e}"))?;
        // SAFETY: mapping the driver buffer the kernel just described.
        let ptr = unsafe {
            libc::mmap(std::ptr::null_mut(), b.length as usize, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED,
                fd.as_raw_fd(), b.m as libc::off_t)
        };
        if ptr == libc::MAP_FAILED {
            return Err("couldn't map the webcam buffer".into());
        }
        maps.push(Mapped { ptr, len: b.length as usize });
        xioctl(fd, QBUF, &mut b).map_err(|e| format!("webcam queue: {e}"))?;
    }

    let mut t = BUF_TYPE_VIDEO_CAPTURE as libc::c_int;
    xioctl(fd, STREAMON, &mut t).map_err(|e| format!("couldn't start the webcam: {e}"))?;
    let _stream = Streaming(fd);

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut frames = 0;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err("the webcam sent no picture".into());
        }
        let mut p = libc::pollfd { fd: fd.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: one valid pollfd.
        if unsafe { libc::poll(&mut p, 1, left.as_millis() as libc::c_int) } <= 0 {
            continue;
        }
        let mut b: Buffer = zeroed();
        b.type_ = BUF_TYPE_VIDEO_CAPTURE;
        b.memory = MEMORY_MMAP;
        match xioctl(fd, DQBUF, &mut b) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
            Err(e) => return Err(format!("webcam read: {e}")),
        }
        frames += 1;
        let m = maps.get(b.index as usize).ok_or("bad webcam buffer")?;
        let used = (b.bytesused as usize).min(m.len);
        if frames > WARMUP_FRAMES && used > 0 {
            // SAFETY: the buffer is dequeued (ours) and `used` is within the mapping.
            let data = unsafe { std::slice::from_raw_parts(m.ptr as *const u8, used) }.to_vec();
            return Ok((pix, data));
        }
        xioctl(fd, QBUF, &mut b).map_err(|e| format!("webcam queue: {e}"))?;
    }
}

pub fn capture(file: &std::path::Path) -> Result<(), String> {
    let fd = open_camera()?;
    let (pix, data) = grab(&fd)?;
    drop(fd);
    let jpeg = if pix.pixelformat == MJPEG {
        with_huffman_tables(&data).ok_or("the webcam sent a broken picture")?
    } else {
        yuyv_to_jpeg(&data, pix.width, pix.height, pix.bytesperline)?
    };
    std::fs::write(file, jpeg).map_err(|e| e.to_string())
}

fn yuyv_to_jpeg(data: &[u8], w: u32, h: u32, stride: u32) -> Result<Vec<u8>, String> {
    let stride = (stride.max(w * 2)) as usize;
    if data.len() < stride * h as usize {
        return Err("the webcam sent a short picture".into());
    }
    let clamp = |v: i32| v.clamp(0, 255) as u8;
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for row in data.chunks_exact(stride).take(h as usize) {
        for px in row[..w as usize * 2].as_chunks::<4>().0 {
            let (y0, u, y1, v) = (px[0] as i32, px[1] as i32 - 128, px[2] as i32, px[3] as i32 - 128);
            for y in [y0, y1] {
                let c = 298 * (y - 16);
                rgb.push(clamp((c + 409 * v + 128) >> 8));
                rgb.push(clamp((c - 100 * u - 208 * v + 128) >> 8));
                rgb.push(clamp((c + 516 * u + 128) >> 8));
            }
        }
    }
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
        .encode(&rgb, w, h, image::ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// Many webcams leave out the Huffman tables (DHT) from MJPEG frames and rely
/// on the standard ones (JPEG spec, Annex K.3). Picture viewers need them in
/// the file, so add them before the scan if the frame has none.
pub(crate) fn with_huffman_tables(jpeg: &[u8]) -> Option<Vec<u8>> {
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return None;
    }
    let mut i = 2;
    while i + 4 <= jpeg.len() {
        if jpeg[i] != 0xFF {
            return None;
        }
        let marker = jpeg[i + 1];
        if marker == 0xC4 {
            return Some(jpeg.to_vec()); // already has tables
        }
        if marker == 0xDA {
            let mut out = Vec::with_capacity(jpeg.len() + 432);
            out.extend_from_slice(&jpeg[..i]);
            out.extend_from_slice(&standard_dht());
            out.extend_from_slice(&jpeg[i..]);
            return Some(out);
        }
        let len = u16::from_be_bytes([jpeg[i + 2], jpeg[i + 3]]) as usize;
        i += 2 + len;
    }
    None
}

fn standard_dht() -> Vec<u8> {
    const DC_LUMA_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
    const DC_CHROMA_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
    const DC_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
    const AC_LUMA_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d];
    const AC_LUMA_VALS: [u8; 162] = [
        0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71,
        0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72,
        0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37,
        0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59,
        0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83,
        0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3,
        0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3,
        0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2,
        0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
    ];
    const AC_CHROMA_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77];
    const AC_CHROMA_VALS: [u8; 162] = [
        0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13, 0x22,
        0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1,
        0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x35, 0x36,
        0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58,
        0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a,
        0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a,
        0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba,
        0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda,
        0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
    ];
    let tables: [(u8, &[u8; 16], &[u8]); 4] = [
        (0x00, &DC_LUMA_BITS, &DC_VALS),
        (0x10, &AC_LUMA_BITS, &AC_LUMA_VALS),
        (0x01, &DC_CHROMA_BITS, &DC_VALS),
        (0x11, &AC_CHROMA_BITS, &AC_CHROMA_VALS),
    ];
    let body: usize = tables.iter().map(|(_, _, v)| 17 + v.len()).sum();
    let mut out = vec![0xFF, 0xC4];
    out.extend_from_slice(&((body + 2) as u16).to_be_bytes());
    for (class_id, bits, vals) in tables {
        out.push(class_id);
        out.extend_from_slice(bits);
        out.extend_from_slice(vals);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A JPEG with its DHT segments removed decodes again once ours are added.
    #[test]
    fn standard_tables_restore_a_stripped_jpeg() {
        let (w, h) = (32u32, 16u32);
        let rgb: Vec<u8> = (0..w * h).flat_map(|i| [(i * 7) as u8, (i * 3) as u8, (i * 5) as u8]).collect();
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90)
            .encode(&rgb, w, h, image::ExtendedColorType::Rgb8)
            .unwrap();
        // Strip every DHT segment, like an MJPEG webcam frame.
        let mut stripped = jpeg[..2].to_vec();
        let mut i = 2;
        loop {
            let marker = jpeg[i + 1];
            if marker == 0xDA {
                stripped.extend_from_slice(&jpeg[i..]);
                break;
            }
            let len = u16::from_be_bytes([jpeg[i + 2], jpeg[i + 3]]) as usize;
            if marker != 0xC4 {
                stripped.extend_from_slice(&jpeg[i..i + 2 + len]);
            }
            i += 2 + len;
        }
        let has_dht = |j: &[u8]| j.windows(2).any(|m| m == [0xFF, 0xC4]);
        assert!(!has_dht(&stripped));
        let fixed = with_huffman_tables(&stripped).unwrap();
        assert!(has_dht(&fixed));
        // Same picture as the original, decoded with the tables we added.
        let a = image::load_from_memory(&jpeg).unwrap().to_rgb8();
        let b = image::load_from_memory(&fixed).unwrap().to_rgb8();
        assert_eq!((b.width(), b.height()), (w, h));
        assert_eq!(a.as_raw(), b.as_raw());
        // Frames that already carry tables are left alone.
        assert_eq!(with_huffman_tables(&jpeg).unwrap(), jpeg);
        assert!(with_huffman_tables(b"not a jpeg").is_none());
    }

    #[test]
    fn yuyv_frames_encode() {
        let (w, h) = (8u32, 4u32);
        let data: Vec<u8> = (0..w * h / 2).flat_map(|_| [120u8, 90, 140, 160]).collect();
        let jpeg = yuyv_to_jpeg(&data, w, h, w * 2).unwrap();
        let img = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((img.width(), img.height()), (w, h));
        assert!(yuyv_to_jpeg(&data[..10], w, h, w * 2).is_err());
    }

    /// Uses the real webcam (its light turns on), so only when asked for:
    /// LOCKDOT_CAMERA_TEST=/tmp/x.jpg cargo test -p lockdot-daemon -- --ignored live_capture
    #[test]
    #[ignore]
    fn live_capture() {
        let path = std::env::var("LOCKDOT_CAMERA_TEST").expect("set LOCKDOT_CAMERA_TEST to an output .jpg path");
        capture(std::path::Path::new(&path)).unwrap();
        let img = image::open(&path).unwrap();
        assert!(img.width() >= 160 && img.height() >= 120, "{}x{}", img.width(), img.height());
        println!("saved {}x{} to {path}", img.width(), img.height());
    }

    #[test]
    fn struct_sizes_match_the_kernel() {
        assert_eq!(size_of::<Capability>(), 104);
        assert_eq!(size_of::<Format>(), if cfg!(target_pointer_width = "64") { 208 } else { 204 });
        assert_eq!(size_of::<RequestBuffers>(), 20);
        if cfg!(target_pointer_width = "64") {
            assert_eq!(size_of::<Buffer>(), 88);
            assert_eq!(QUERYCAP, 0x8068_5600);
            assert_eq!(S_FMT, 0xC0D0_5605);
            assert_eq!(DQBUF, 0xC058_5611);
            assert_eq!(STREAMON, 0x4004_5612);
        }
    }
}
