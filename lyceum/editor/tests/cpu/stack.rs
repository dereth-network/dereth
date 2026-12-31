//! Behaviour: none (tooling: how the program is linked)

/// The first thread runs the game, which needs more than the 1 MB that Windows gives by itself. The
/// program's header says how much it asks for.
#[test]
fn on_windows_the_program_asks_for_as_much_stack_as_elsewhere() {
    let program = std::fs::read(env!("CARGO_BIN_EXE_lyceum-editor")).unwrap();
    let number = |at: usize| u32::from_le_bytes(program[at..at + 4].try_into().unwrap());
    let header = number(0x3c) as usize;
    // The low half of the 64-bit number in the optional header, which follows 24 bytes.
    assert_eq!(number(header + 24 + 72), 8 << 20);
}
