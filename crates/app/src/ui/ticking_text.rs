//! Menu bar text whose digits change without redrawing the menu bar item.
//!
//! Setting a status item's title every second makes AppKit lay the text out
//! several times, redraw the button and take new snapshots of it. This view
//! draws the text once and gives each digit its own Core Animation layer, so a
//! tick only swaps small, already drawn images. See `docs/performance-audit.md`.
//!
//! What is kept, and when it is made again:
//! - where each digit sits: when the text changes in more than its digits, or
//!   the font or the display's scale changes;
//! - the drawn images: also when the menu bar turns from light to dark or back.

use std::cell::RefCell;
use std::collections::HashMap;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::*;
use objc2_core_graphics::CGImage;
use objc2_foundation::{
    NSArray, NSAttributedString, NSDictionary, NSMutableAttributedString, NSPoint, NSRange, NSRect,
};
use objc2_quartz_core::{CALayer, CATransaction};

use super::widgets::{rect, s};

/// Digits start at one of this many positions within a pixel.
const PHASES: f64 = 8.0;

#[derive(Default)]
struct Content {
    text: String,
    /// Top-left corner of the text, as AppKit places a title.
    origin: NSPoint,
    font: Option<Retained<NSFont>>,
    /// The scale and colours that the images were drawn for.
    scale: f64,
    is_dark: bool,
    base: Option<Retained<CALayer>>,
    digits: Vec<Digit>,
    images: HashMap<(u8, u8), Retained<CGImage>>,
}

struct Digit {
    /// Byte position in the text.
    index: usize,
    phase: u8,
    layer: Retained<CALayer>,
}

#[derive(Default)]
pub struct Ivars {
    content: RefCell<Content>,
    /// How often everything has been drawn, for tests.
    #[cfg(feature = "dev-tools")]
    painted: std::cell::Cell<u32>,
}

define_class!(
    // SAFETY: NSView allows subclassing, overridden methods call `super` where
    // AppKit expects it, and `Drop` is not implemented.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoonlineTickingText"]
    #[ivars = Ivars]
    pub struct TickingText;

    impl TickingText {
        /// Clicks belong to the button underneath.
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, _: NSPoint) -> Option<Retained<NSView>> {
            None
        }

        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn appearance_changed(&self) {
            // SAFETY: forwarding to the superclass.
            let _: () = unsafe { msg_send![super(self), viewDidChangeEffectiveAppearance] };
            // To take its snapshots of the item, macOS gives the button another
            // appearance and back: four changes for every snapshot, all of them
            // dark or all of them light. Only a change between the two needs
            // new images.
            if self.is_dark() != self.ivars().content.borrow().is_dark {
                self.paint();
            }
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn backing_changed(&self) {
            // SAFETY: forwarding to the superclass.
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            if self.scale() != self.ivars().content.borrow().scale {
                self.rebuild();
            }
        }
    }
);

impl TickingText {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars::default());
        // SAFETY: `init` is inherited from NSView.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        // Setting the layer first makes this a layer-hosting view: AppKit then
        // leaves the layer's contents to us.
        this.setLayer(Some(&CALayer::new()));
        this.setWantsLayer(true);
        // The button speaks for the whole item.
        this.setAccessibilityElement(false);
        this
    }

    /// Draws new text at a position in the view.
    pub fn set(&self, text: &str, origin: NSPoint, font: &NSFont) {
        {
            let mut content = self.ivars().content.borrow_mut();
            content.text = text.to_owned();
            content.origin = origin;
            content.font = Some(font.retain());
        }
        self.rebuild();
    }

    /// Shows text that differs from the current text only in its digits.
    /// Returns `false`, changing nothing, if it differs in any other way.
    pub fn update_digits(&self, text: &str) -> bool {
        let mut content = self.ivars().content.borrow_mut();
        let content = &mut *content;
        if !same_shape(&content.text, text) {
            return false;
        }
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        for i in 0..content.digits.len() {
            let index = content.digits[i].index;
            if content.text.as_bytes()[index] != text.as_bytes()[index] {
                self.show_digit(content, i, text.as_bytes()[index]);
            }
        }
        CATransaction::commit();
        content.text.replace_range(.., text);
        true
    }

    /// Works out where every digit goes, then draws.
    fn rebuild(&self) {
        {
            let mut content = self.ivars().content.borrow_mut();
            let content = &mut *content;
            let (Some(font), Some(root)) = (content.font.clone(), self.layer()) else { return };
            content.digits.clear();
            content.scale = self.scale();
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            // SAFETY: removes sublayers that only this view added.
            unsafe { root.setSublayers(None) };

            let bounds = self.bounds();
            let base = CALayer::new();
            base.setFrame(bounds);
            root.addSublayer(&base);
            content.base = Some(base);

            let scale = content.scale;
            let digit_width = attributed("0", &font, false).size().width;
            let width = (digit_width * scale).ceil() + 3.0;
            let text = &content.text;
            for (index, _) in text.bytes().enumerate().filter(|(_, b)| b.is_ascii_digit()) {
                let x = content.origin.x + attributed(&text[..index], &font, false).size().width;
                // Layers sit on whole pixels, or they would look blurred. The
                // rest of the position goes into the image.
                // Rounding down never crosses one of the coarser steps at which
                // text is drawn, so the digit lands exactly where AppKit puts it.
                let eighths = (x * scale * PHASES).floor();
                let pixel = (eighths / PHASES).floor();
                let layer = CALayer::new();
                layer.setFrame(rect((pixel - 1.0) / scale, 0.0, width / scale, bounds.size.height));
                root.addSublayer(&layer);
                content.digits.push(Digit { index, phase: (eighths - pixel * PHASES) as u8, layer });
            }
            CATransaction::commit();
        }
        self.paint();
    }

    /// Draws every image again, in the colours of the menu bar as it is now.
    fn paint(&self) {
        #[cfg(feature = "dev-tools")]
        self.ivars().painted.set(self.ivars().painted.get() + 1);
        let mut content = self.ivars().content.borrow_mut();
        let content = &mut *content;
        let (Some(font), Some(base)) = (content.font.clone(), content.base.clone()) else { return };
        content.is_dark = self.is_dark();
        content.images.clear();
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        let bounds = self.bounds();
        // Everything but the digits, which keep their place but are not drawn.
        let text = attributed(&content.text, &font, true);
        let y = bounds.size.height - content.origin.y - text.size().height;
        set_image(
            &base,
            self.draw(content.is_dark, bounds, &text, NSPoint::new(content.origin.x, y)).as_deref(),
        );
        for i in 0..content.digits.len() {
            let byte = content.text.as_bytes()[content.digits[i].index];
            self.show_digit(content, i, byte);
        }
        CATransaction::commit();
    }

    fn show_digit(&self, content: &mut Content, digit: usize, byte: u8) {
        let Digit { phase, layer, .. } = &content.digits[digit];
        let key = (byte, *phase);
        if !content.images.contains_key(&key)
            && let Some(font) = &content.font
        {
            let text = attributed(char::from(byte).encode_utf8(&mut [0; 4]), font, false);
            let bounds = layer.bounds();
            let x = (1.0 + f64::from(*phase) / PHASES) / content.scale;
            let y = bounds.size.height - content.origin.y - text.size().height;
            if let Some(image) = self.draw(content.is_dark, bounds, &text, NSPoint::new(x, y)) {
                content.images.insert(key, image);
            }
        }
        set_image(layer, content.images.get(&key).map(|i| &**i));
    }

    #[cfg(feature = "dev-tools")]
    pub fn times_painted(&self) -> u32 {
        self.ivars().painted.get()
    }

    fn scale(&self) -> f64 {
        self.window().map_or(2.0, |w| w.backingScaleFactor())
    }

    /// Whether the menu bar is dark behind the item.
    fn is_dark(&self) -> bool {
        // SAFETY: reading AppKit string constants.
        let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
        let names = NSArray::from_slice(&[light, dark]);
        self.effectiveAppearance().bestMatchFromAppearancesWithNames(&names).is_some_and(|n| &*n == dark)
    }

    /// Draws text the way this view would show it: same colours, same scale.
    fn draw(
        &self,
        is_dark: bool,
        area: NSRect,
        text: &NSAttributedString,
        at: NSPoint,
    ) -> Option<Retained<CGImage>> {
        let area = rect(0.0, 0.0, area.size.width, area.size.height);
        let image = self.bitmapImageRepForCachingDisplayInRect(area)?;
        let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&image)?;
        // macOS draws a menu bar title in the label colour of the vibrant
        // appearance on a dark menu bar, but of the plain one on a light one.
        // SAFETY: reading AppKit string constants.
        let name = unsafe { if is_dark { NSAppearanceNameVibrantDark } else { NSAppearanceNameAqua } };
        let appearance = NSAppearance::appearanceNamed(name)?;
        NSGraphicsContext::saveGraphicsState_class();
        NSGraphicsContext::setCurrentContext(Some(&context));
        appearance.performAsCurrentDrawingAppearance(&block2::RcBlock::new({
            let text = text.retain();
            move || text.drawAtPoint(at)
        }));
        NSGraphicsContext::restoreGraphicsState_class();
        image.CGImage()
    }
}

fn set_image(layer: &CALayer, image: Option<&CGImage>) {
    // SAFETY: Core Animation documents CGImage as a valid type for `contents`.
    unsafe { layer.setContents(image.map(|i| i.as_ref())) };
}

fn attributed(text: &str, font: &NSFont, hide_digits: bool) -> Retained<NSAttributedString> {
    // SAFETY: reading AppKit string constants.
    let keys = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let values: [&AnyObject; 2] = [font.as_ref(), &NSColor::labelColor()];
    let attributes = NSDictionary::from_slices(&keys, &values);
    // SAFETY: each key is paired with the type AppKit documents for it.
    let plain = unsafe { NSAttributedString::new_with_attributes(&s(text), &attributes) };
    if !hide_digits {
        return plain;
    }
    let string =
        NSMutableAttributedString::initWithAttributedString(NSMutableAttributedString::alloc(), &plain);
    let mut position = 0;
    for c in text.chars() {
        let length = c.len_utf16();
        if c.is_ascii_digit() {
            // SAFETY: the key takes a colour, and the range is inside the
            // string because both count UTF-16 units.
            unsafe {
                string.addAttribute_value_range(
                    NSForegroundColorAttributeName,
                    &NSColor::clearColor(),
                    NSRange::new(position, length),
                );
            }
        }
        position += length;
    }
    Retained::into_super(string)
}

/// Whether two texts differ only in the value of their digits.
fn same_shape(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes().zip(b.bytes()).all(|(a, b)| a == b || (a.is_ascii_digit() && b.is_ascii_digit()))
}
