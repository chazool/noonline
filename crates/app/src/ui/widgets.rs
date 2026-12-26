//! Small builders for native controls.

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::{NSArray, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

use crate::platform::action::on_action;

/// Standard gap between related controls.
pub const GAP: f64 = 8.0;
/// Standard margin around content.
pub const MARGIN: f64 = 16.0;

pub fn s(text: &str) -> Retained<NSString> {
    NSString::from_str(text)
}

pub fn label(text: &str, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&s(text), mtm);
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label.setContentCompressionResistancePriority_forOrientation(
        250.0,
        NSLayoutConstraintOrientation::Horizontal,
    );
    label
}

pub fn secondary(text: &str, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let label = label(text, mtm);
    label.setFont(Some(&NSFont::systemFontOfSize(11.0)));
    label.setTextColor(Some(&NSColor::secondaryLabelColor()));
    label
}

/// Multi-line explanatory text.
pub fn note(text: &str, width: f64, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let label = NSTextField::wrappingLabelWithString(&s(text), mtm);
    label.setFont(Some(&NSFont::systemFontOfSize(11.0)));
    label.setTextColor(Some(&NSColor::secondaryLabelColor()));
    label.setSelectable(false);
    label.setPreferredMaxLayoutWidth(width);
    label
}

/// Sets text only when it differs, so unchanged labels are not redrawn.
pub fn set_text(label: &NSTextField, text: &str) {
    let text = s(text);
    if label.stringValue() != text {
        label.setStringValue(&text);
    }
}

pub fn symbol(name: &str, description: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&s(name), Some(&s(description)))
}

pub fn button(title: &str, mtm: MainThreadMarker, action: impl Fn() + 'static) -> Retained<NSButton> {
    // SAFETY: no target or action is passed; `on_action` sets them.
    let button = unsafe { NSButton::buttonWithTitle_target_action(&s(title), None, None, mtm) };
    on_action(&button, action);
    button
}

/// Borderless symbol button with a tooltip that doubles as its spoken name.
pub fn icon_button(name: &str, description: &str, mtm: MainThreadMarker) -> Retained<NSButton> {
    // SAFETY: no target or action is passed.
    let button = unsafe { NSButton::buttonWithTitle_target_action(&s(""), None, None, mtm) };
    button.setImage(symbol(name, description).as_deref());
    button.setImagePosition(NSCellImagePosition::ImageOnly);
    button.setBordered(false);
    button.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
    button.setToolTip(Some(&s(description)));
    button.setAccessibilityLabel(Some(&s(description)));
    button
}

pub fn checkbox(title: &str, mtm: MainThreadMarker) -> Retained<NSButton> {
    // SAFETY: no target or action is passed.
    unsafe { NSButton::checkboxWithTitle_target_action(&s(title), None, None, mtm) }
}

pub fn set_checked(checkbox: &NSButton, checked: bool) {
    checkbox.setState(if checked { NSControlStateValueOn } else { NSControlStateValueOff });
}

pub fn is_checked(checkbox: &NSButton) -> bool {
    checkbox.state() == NSControlStateValueOn
}

pub fn popup<'a>(
    titles: impl IntoIterator<Item = &'a str>,
    description: &str,
    mtm: MainThreadMarker,
) -> Retained<NSPopUpButton> {
    let popup = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, false);
    set_popup_titles(&popup, titles);
    popup.setAccessibilityLabel(Some(&s(description)));
    popup
}

/// Goes through the menu because the pop-up's own method drops duplicates, and
/// two clocks may share a name.
pub fn set_popup_titles<'a>(popup: &NSPopUpButton, titles: impl IntoIterator<Item = &'a str>) {
    popup.removeAllItems();
    let menu = popup.menu();
    for title in titles {
        let item = NSMenuItem::new(popup.mtm());
        item.setTitle(&s(title));
        if let Some(menu) = &menu {
            menu.addItem(&item);
        }
    }
}

pub fn segmented(
    titles: &[&str],
    mode: NSSegmentSwitchTracking,
    mtm: MainThreadMarker,
) -> Retained<NSSegmentedControl> {
    let titles: Vec<_> = titles.iter().map(|t| s(t)).collect();
    // SAFETY: no target or action is passed.
    unsafe {
        NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
            &NSArray::from_retained_slice(&titles),
            mode,
            None,
            None,
            mtm,
        )
    }
}

pub fn stack(
    views: &[&NSView],
    orientation: NSUserInterfaceLayoutOrientation,
    spacing: f64,
    mtm: MainThreadMarker,
) -> Retained<NSStackView> {
    let stack = NSStackView::stackViewWithViews(&NSArray::from_slice(views), mtm);
    stack.setOrientation(orientation);
    stack.setSpacing(spacing);
    stack.setAlignment(match orientation {
        NSUserInterfaceLayoutOrientation::Horizontal => NSLayoutAttribute::CenterY,
        _ => NSLayoutAttribute::Leading,
    });
    stack
}

pub fn row(views: &[&NSView], mtm: MainThreadMarker) -> Retained<NSStackView> {
    stack(views, NSUserInterfaceLayoutOrientation::Horizontal, GAP, mtm)
}

pub fn column(views: &[&NSView], spacing: f64, mtm: MainThreadMarker) -> Retained<NSStackView> {
    stack(views, NSUserInterfaceLayoutOrientation::Vertical, spacing, mtm)
}

pub fn insets(stack: &NSStackView, vertical: f64, horizontal: f64) {
    stack.setEdgeInsets(NSEdgeInsets {
        top: vertical,
        left: horizontal,
        bottom: vertical,
        right: horizontal,
    });
}

/// Invisible view that takes up the free width in a row.
pub fn spacer(mtm: MainThreadMarker) -> Retained<NSView> {
    let view = NSView::new(mtm);
    view.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
    view
}

pub fn separator(mtm: MainThreadMarker) -> Retained<NSBox> {
    let line = NSBox::new(mtm);
    line.setBoxType(NSBoxType::Separator);
    line
}

/// Two-column form: right-aligned captions, left-aligned controls.
pub fn form(rows: &[(&str, &NSView)], mtm: MainThreadMarker) -> Retained<NSGridView> {
    let rows: Vec<Retained<NSArray<NSView>>> = rows
        .iter()
        .map(|(caption, control)| {
            let caption = NSTextField::labelWithString(&s(caption), mtm);
            NSArray::from_slice(&[&**caption as &NSView, *control])
        })
        .collect();
    let grid = NSGridView::gridViewWithViews(&NSArray::from_retained_slice(&rows), mtm);
    grid.setRowSpacing(12.0);
    grid.setColumnSpacing(GAP);
    grid.setRowAlignment(NSGridRowAlignment::FirstBaseline);
    grid.columnAtIndex(0).setXPlacement(NSGridCellPlacement::Trailing);
    grid.columnAtIndex(1).setXPlacement(NSGridCellPlacement::Leading);
    grid
}

/// Pins a view to its parent's edges.
pub fn fill(parent: &NSView, child: &NSView, margin: f64) {
    child.setTranslatesAutoresizingMaskIntoConstraints(false);
    parent.addSubview(child);
    let constraints = [
        child.leadingAnchor().constraintEqualToAnchor_constant(&parent.leadingAnchor(), margin),
        child.trailingAnchor().constraintEqualToAnchor_constant(&parent.trailingAnchor(), -margin),
        child.topAnchor().constraintEqualToAnchor_constant(&parent.topAnchor(), margin),
        child.bottomAnchor().constraintEqualToAnchor_constant(&parent.bottomAnchor(), -margin),
    ];
    NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&constraints));
}

pub fn fix_width(view: &NSView, width: f64) {
    view.widthAnchor().constraintEqualToConstant(width).setActive(true);
}

pub fn fix_height(view: &NSView, height: f64) {
    view.heightAnchor().constraintEqualToConstant(height).setActive(true);
}

/// Vertical scrolling without a background of its own.
pub fn scroll(document: &NSView, mtm: MainThreadMarker) -> Retained<NSScrollView> {
    let scroll = NSScrollView::new(mtm);
    scroll.setDrawsBackground(false);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    scroll.setDocumentView(Some(document));
    scroll
}

/// How far a list is scrolled down.
pub fn scroll_offset(scroll: &NSScrollView) -> f64 {
    scroll.contentView().bounds().origin.y
}

/// Scrolls a list down, as far as its content allows.
pub fn set_scroll_offset(scroll: &NSScrollView, offset: f64) {
    let clip = scroll.contentView();
    let mut wanted = clip.bounds();
    wanted.origin.y = offset;
    clip.scrollToPoint(clip.constrainBoundsRect(wanted).origin);
    scroll.reflectScrolledClipView(&clip);
}

pub fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}
