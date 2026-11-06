use std::{cell::RefCell, rc::Rc};
use v7_vt::{Terminal, clipboard::Clipboard};
#[derive(Debug)]
struct Handler(Rc<RefCell<Vec<u8>>>);
impl Clipboard for Handler {
    fn write(&mut self, text: &[u8]) -> bool {
        *self.0.borrow_mut() = text.to_vec();
        true
    }
    fn read(&mut self) -> Option<Vec<u8>> {
        Some(self.0.borrow().clone())
    }
}
#[test]
fn osc52_write_and_read_use_platform_mediation() {
    let bytes = Rc::new(RefCell::new(Vec::new()));
    let mut terminal = Terminal::new(20, 3).unwrap();
    terminal
        .clipboard(Box::new(Handler(bytes.clone())), 64 * 1024 * 1024)
        .unwrap();
    terminal.write(b"\x1b]52;c;aGVsbG8=\x07");
    assert_eq!(&*bytes.borrow(), b"hello");
    terminal.write(b"\x1b]52;c;?\x07");
    let mut output = [0; 8192];
    let n = terminal.replies(&mut output).unwrap();
    assert!(output[..n].windows(8).any(|w| w == b"aGVsbG8="));
}
#[test]
fn large_osc52_read_grows_only_explicit_response_storage() {
    let bytes = Rc::new(RefCell::new(vec![b'a'; 20000]));
    let mut terminal = Terminal::new(20, 3).unwrap();
    terminal.clipboard(Box::new(Handler(bytes)), 0).unwrap();
    terminal.write(b"\x1b]52;c;?\x07");
    assert!(terminal.reply_len() > 20000);
    let mut output = vec![0; terminal.reply_len()];
    assert_eq!(terminal.replies(&mut output).unwrap(), output.len());
}
#[test]
fn ordinary_query_flood_does_not_grow_clipboard_response_storage() {
    let mut terminal = Terminal::new(20, 3).unwrap();
    terminal.write(b"\x1b[6n".repeat(4096).as_slice());
    assert!(terminal.reply_len() <= 8192);
    let mut output = vec![0; 32768];
    assert!(terminal.replies(&mut output).is_err());
}
