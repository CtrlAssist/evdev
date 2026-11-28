#![cfg(feature = "device-test")]

mod common;

use common::{final_dot_state, final_event_state, get_test_device, key_click, key_event};
use evdev::{EventType, InputEvent, KeyCode, SwitchCode};

#[test]
pub fn test_compensate_keys() -> std::io::Result<()> {
    let (mut input, mut output) = get_test_device()?;

    let dot_state: i32 = 0;

    // Make overflow.
    for _ in 0..30 {
        output.emit(&key_click(KeyCode::KEY_DOT))?;
    }

    let dot_state = final_dot_state(dot_state, input.fetch_events()?);

    assert_eq!(0, dot_state);

    // Press and release.
    output.emit(&key_click(KeyCode::KEY_DOT))?;

    let dot_state = final_dot_state(dot_state, input.fetch_events()?);

    assert_eq!(0, dot_state);

    // Just press.
    output.emit(&[key_event(KeyCode::KEY_DOT, 1)])?;

    let dot_state = final_dot_state(dot_state, input.fetch_events()?);

    assert_eq!(1, dot_state);

    Ok(())
}

#[test]
pub fn test_compensate_with_key_down() -> std::io::Result<()> {
    let (mut input, mut output) = get_test_device()?;

    output.emit(&[InputEvent::new(EventType::KEY.0, KeyCode::KEY_A.0, 1)])?;
    output.emit(&[InputEvent::new(EventType::KEY.0, KeyCode::KEY_B.0, 1)])?;

    // Make overflow.
    for _ in 0..30 {
        output.emit(&key_click(KeyCode::KEY_DOT))?;
    }

    assert_eq!(0, input.fetch_events()?.into_iter().count());

    // Press and release.
    output.emit(&key_click(KeyCode::KEY_DOT))?;

    let events = input
        .fetch_events()?
        .into_iter()
        .collect::<Vec<InputEvent>>();

    assert_eq!(Some(1), final_event_state(KeyCode::KEY_A, &events));
    assert_eq!(Some(1), final_event_state(KeyCode::KEY_B, &events));

    Ok(())
}

#[test]
pub fn test_compensate_with_switch_down() -> std::io::Result<()> {
    let (mut input, mut output) = get_test_device()?;

    let dot_state: i32 = 0;

    output.emit(&[InputEvent::new(
        EventType::SWITCH.0,
        SwitchCode::SW_LID.0,
        1,
    )])?;

    // Make overflow.
    for _ in 0..30 {
        output.emit(&key_click(KeyCode::KEY_DOT))?;
    }

    let dot_state = final_dot_state(dot_state, input.fetch_events()?);

    assert_eq!(0, dot_state);

    // Press and release.
    output.emit(&key_click(KeyCode::KEY_DOT))?;

    let dot_state = final_dot_state(dot_state, input.fetch_events()?);

    assert_eq!(0, dot_state);

    Ok(())
}

/// Drains a non-blocking device: everything it has to hand over until a
/// fetch would block.
fn fetch_until_would_block(input: &mut evdev::Device) -> std::io::Result<Vec<InputEvent>> {
    let mut events = Vec::new();
    loop {
        match input.fetch_events() {
            Ok(fetched) => events.extend(fetched),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => return Ok(events),
            Err(error) => return Err(error),
        }
    }
}

#[test]
pub fn test_compensate_without_further_events() -> std::io::Result<()> {
    let (mut input, mut output) = get_test_device()?;
    input.set_nonblocking(true)?;

    output.emit(&[key_event(KeyCode::KEY_A, 1)])?;

    let events = fetch_until_would_block(&mut input)?;
    assert_eq!(Some(1), final_event_state(KeyCode::KEY_A, &events));

    // Release, then make overflow so that the release is dropped.
    output.emit(&[key_event(KeyCode::KEY_A, 0)])?;
    for _ in 0..30 {
        output.emit(&key_click(KeyCode::KEY_DOT))?;
    }

    // The device reports nothing more, and the release still has to come
    // from the resync.
    let events = fetch_until_would_block(&mut input)?;
    assert_eq!(Some(0), final_event_state(KeyCode::KEY_A, &events));

    Ok(())
}

#[test]
pub fn test_compensate_discards_stale_events() -> std::io::Result<()> {
    let (mut input, mut output) = get_test_device()?;
    input.set_nonblocking(true)?;

    // Make overflow, then press: the press is read in the same batch as the
    // SYN_DROPPED, after the dropped frame.
    for _ in 0..30 {
        output.emit(&key_click(KeyCode::KEY_DOT))?;
    }
    output.emit(&[key_event(KeyCode::KEY_A, 1)])?;

    // This reads the batch and finds the SYN_DROPPED; the resync is due on
    // the next fetch.
    assert_eq!(0, input.fetch_events()?.into_iter().count());

    // Released before the resync fetches the state. The kernel drops this
    // event from its queue when the key state is read.
    output.emit(&[key_event(KeyCode::KEY_A, 0)])?;

    let events = fetch_until_would_block(&mut input)?;
    assert_ne!(Some(1), final_event_state(KeyCode::KEY_A, &events));
    assert!(!input
        .cached_state()
        .key_vals()
        .unwrap()
        .contains(KeyCode::KEY_A));

    Ok(())
}
