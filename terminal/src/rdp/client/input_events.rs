use std::collections::BTreeSet;

use ironrdp::pdu::input::MousePdu;
use ironrdp::pdu::input::fast_path::FastPathInputEvent;
use ironrdp::pdu::input::fast_path::KeyboardFlags;
use ironrdp::pdu::input::mouse::PointerFlags;

use super::Input;
use super::scancode::scancode;

/// Converts a browser event to RDP input, tracking physical keys for focus-loss release.
pub(super) fn input_events(
    input: Input,
    held: &mut BTreeSet<(u8, bool)>,
) -> Vec<FastPathInputEvent> {
    match input {
        Input::Key { code, key, pressed } => keyboard_events(&code, &key, pressed, held),
        Input::Mouse { x, y, button } => mouse_events(x, y, button),
        Input::Wheel { x, y, delta } => wheel_events(x, y, delta),
        Input::Release => release_keys(held),
        Input::Resize | Input::Paste { .. } => Vec::new(),
        Input::ClipboardShortcut { code, shift } => clipboard_shortcut(code, shift, held),
    }
}

/// Temporarily normalizes modifiers, then restores physically held keys.
fn clipboard_shortcut(
    code: &str,
    shift: bool,
    held: &mut BTreeSet<(u8, bool)>,
) -> Vec<FastPathInputEvent> {
    let saved = held.clone();
    let mut events = release_keys(held);
    events.extend(keyboard_events("ControlLeft", "", true, held));
    if shift {
        events.extend(keyboard_events("ShiftLeft", "", true, held));
    }
    events.extend(keyboard_events(code, "", true, held));
    events.extend(keyboard_events(code, "", false, held));
    events.extend(release_keys(held));
    for &(code, extended) in &saved {
        events.push(FastPathInputEvent::KeyboardEvent(
            keyboard_flags(true, extended),
            code,
        ));
    }
    *held = saved;
    events
}

fn keyboard_events(
    code: &str,
    key: &str,
    pressed: bool,
    held: &mut BTreeSet<(u8, bool)>,
) -> Vec<FastPathInputEvent> {
    if let Some((code, extended)) = scancode(code) {
        if pressed {
            held.insert((code, extended));
        } else {
            held.remove(&(code, extended));
        }
        vec![FastPathInputEvent::KeyboardEvent(
            keyboard_flags(pressed, extended),
            code,
        )]
    } else if key.chars().count() == 1 {
        key.encode_utf16()
            .map(|unit| {
                FastPathInputEvent::UnicodeKeyboardEvent(keyboard_flags(pressed, false), unit)
            })
            .collect()
    } else {
        Vec::new()
    }
}

fn mouse_events(x: u16, y: u16, button: Option<(i16, bool)>) -> Vec<FastPathInputEvent> {
    let flags = match button {
        None => PointerFlags::MOVE,
        Some((button, pressed)) => {
            let flag = match button {
                0 => PointerFlags::LEFT_BUTTON,
                1 => PointerFlags::MIDDLE_BUTTON_OR_WHEEL,
                2 => PointerFlags::RIGHT_BUTTON,
                _ => return Vec::new(),
            };
            flag | if pressed {
                PointerFlags::DOWN
            } else {
                PointerFlags::empty()
            }
        }
    };
    vec![FastPathInputEvent::MouseEvent(MousePdu {
        flags,
        x_position: x,
        y_position: y,
        number_of_wheel_rotation_units: 0,
    })]
}

fn wheel_events(x: u16, y: u16, delta: i16) -> Vec<FastPathInputEvent> {
    vec![FastPathInputEvent::MouseEvent(MousePdu {
        flags: PointerFlags::VERTICAL_WHEEL,
        x_position: x,
        y_position: y,
        number_of_wheel_rotation_units: delta,
    })]
}

fn release_keys(held: &mut BTreeSet<(u8, bool)>) -> Vec<FastPathInputEvent> {
    std::mem::take(held)
        .into_iter()
        .map(|(code, extended)| {
            FastPathInputEvent::KeyboardEvent(keyboard_flags(false, extended), code)
        })
        .collect()
}

fn keyboard_flags(pressed: bool, extended: bool) -> KeyboardFlags {
    let mut flags = if pressed {
        KeyboardFlags::empty()
    } else {
        KeyboardFlags::RELEASE
    };
    if extended {
        flags |= KeyboardFlags::EXTENDED;
    }
    flags
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_shortcut_restores_held_modifiers_and_releases_the_letter() {
        let mut held = BTreeSet::new();
        keyboard_events("ControlRight", "", true, &mut held);
        keyboard_events("ShiftRight", "", true, &mut held);
        let saved = held.clone();
        let events = input_events(
            Input::ClipboardShortcut {
                code: "KeyV",
                shift: true,
            },
            &mut held,
        );
        let mut remote_held = saved.clone();
        let mut pasted = false;
        for event in events {
            let FastPathInputEvent::KeyboardEvent(flags, code) = event else {
                panic!("expected scan codes")
            };
            let key = (code, flags.contains(KeyboardFlags::EXTENDED));
            if flags.contains(KeyboardFlags::RELEASE) {
                remote_held.remove(&key);
            } else {
                remote_held.insert(key);
                if key == scancode("KeyV").unwrap() {
                    assert!(remote_held.contains(&scancode("ControlLeft").unwrap()));
                    assert!(remote_held.contains(&scancode("ShiftLeft").unwrap()));
                    pasted = true;
                }
            }
        }
        assert!(pasted);
        assert_eq!(remote_held, saved);
        assert_eq!(held, saved);
    }
}
