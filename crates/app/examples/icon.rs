//! Draws the app icon: a day split at noon, from night to daylight.
//!
//! `scripts/make-icon.sh` turns the output into `packaging/AppIcon.icns`.

use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_app_kit::*;
use objc2_foundation::{NSArray, NSDictionary, NSPoint, NSRect, NSSize, NSString};

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

fn rgb(hex: u32) -> Retained<NSColor> {
    let channel = |shift: u32| f64::from((hex >> shift) & 0xff) / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(channel(16), channel(8), channel(0), 1.0)
}

fn gradient(top: u32, bottom: u32, area: NSRect) {
    let colors = NSArray::from_retained_slice(&[rgb(bottom), rgb(top)]);
    if let Some(gradient) = NSGradient::initWithColors(NSGradient::alloc(), &colors) {
        gradient.drawInRect_angle(area, 90.0);
    }
}

/// Draws on a 1024-point canvas with Apple's standard icon margins.
fn draw() {
    let body = rect(100.0, 100.0, 824.0, 824.0);
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(body, 185.0, 185.0).addClip();
    gradient(0x1b1f4b, 0x3a3f8f, rect(100.0, 100.0, 412.0, 824.0));
    gradient(0xffc55c, 0xff8f4a, rect(512.0, 100.0, 412.0, 824.0));

    // One disc: moonlit on the night side, sunlit on the day side.
    let disc = NSBezierPath::bezierPathWithOvalInRect(rect(302.0, 302.0, 420.0, 420.0));
    for (side, color) in [(100.0, 0xc9cdf5), (512.0, 0xfff6e0)] {
        NSGraphicsContext::saveGraphicsState_class();
        NSBezierPath::bezierPathWithRect(rect(side, 100.0, 412.0, 824.0)).addClip();
        rgb(color).setFill();
        disc.fill();
        NSGraphicsContext::restoreGraphicsState_class();
    }
    // The noon line.
    NSColor::whiteColor().setFill();
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect(496.0, 196.0, 32.0, 632.0), 16.0, 16.0)
        .fill();
}

fn main() {
    let directory = std::env::args().nth(1).expect("usage: icon <directory.iconset>");
    std::fs::create_dir_all(&directory).expect("a writable directory");
    for (points, scale) in [16, 32, 128, 256, 512].into_iter().flat_map(|p| [(p, 1), (p, 2)]) {
        let pixels = points * scale;
        // SAFETY: null planes ask AppKit to allocate the bitmap itself, and the
        // remaining values describe plain 8-bit RGBA.
        let image = unsafe {
            NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(), std::ptr::null_mut(), pixels, pixels, 8, 4, true, false,
                NSDeviceRGBColorSpace, 0, 0,
            )
        }
        .expect("a bitmap");
        let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&image).expect("a context");
        NSGraphicsContext::saveGraphicsState_class();
        NSGraphicsContext::setCurrentContext(Some(&context));
        let to_canvas = objc2_foundation::NSAffineTransform::transform();
        to_canvas.scaleBy(pixels as f64 / 1024.0);
        to_canvas.concat();
        draw();
        NSGraphicsContext::restoreGraphicsState_class();
        // SAFETY: an empty property dictionary is valid for PNG.
        let data = unsafe {
            image.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
        }
        .expect("PNG data");
        let suffix = if scale == 2 { "@2x" } else { "" };
        let path = format!("{directory}/icon_{points}x{points}{suffix}.png");
        assert!(data.writeToFile_atomically(&NSString::from_str(&path), true), "{path}");
    }
}
