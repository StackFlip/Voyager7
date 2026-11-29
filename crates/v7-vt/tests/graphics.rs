#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! Kitty graphics through libghostty-vt with Voyager7's decoders (ADR 0016):
//! queries, formats, compression, placement, scaling, cropping, layers,
//! deletion, Unicode placeholders, scrolling, the alternate screen and media.
use v7_vt::{
    Terminal,
    graphics::{Format, Media},
    render::{Layer, Placement, RenderState},
};

const CELL: (u32, u32) = (10, 20);

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let v = chunk
            .iter()
            .enumerate()
            .fold(0_u32, |v, (i, b)| v | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[(v >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn terminal() -> Terminal {
    let mut terminal = Terminal::new(40, 10).unwrap();
    terminal.set_cell_pixels(CELL.0, CELL.1).unwrap();
    terminal
}

fn replies(terminal: &mut Terminal) -> Vec<u8> {
    let mut bytes = vec![0; 4096];
    let len = terminal.replies(&mut bytes).unwrap();
    bytes.truncate(len);
    bytes
}

fn placements(terminal: &mut Terminal) -> Vec<Placement> {
    let mut state = RenderState::new().unwrap();
    state.update(terminal).unwrap();
    assert!(state.placements_changed);
    // An unchanged list isn't read again.
    state.update(terminal).unwrap();
    assert!(!state.placements_changed);
    state.placements.clone()
}

fn send(terminal: &mut Terminal, control: &str, payload: &[u8]) {
    terminal.write(format!("\x1b_G{control};{}\x1b\\", base64(payload)).as_bytes());
}

/// 3x2 RGBA: distinct, partly transparent pixels.
const RGBA: [u8; 24] = [
    255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, //
    10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 0,
];

#[test]
fn query_answers_ok_and_a_zero_budget_answers_nothing() {
    let mut terminal = terminal();
    terminal.write(b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[c");
    let reply = replies(&mut terminal);
    assert!(
        reply.starts_with(b"\x1b_Gi=31;OK\x1b\\\x1b[?"),
        "{:?}",
        String::from_utf8_lossy(&reply)
    );
    terminal.set_image_storage_limit(0).unwrap();
    terminal.write(b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[c");
    let reply = replies(&mut terminal);
    // Kitty's detection: DA1 arrives alone, so the protocol is unsupported.
    assert!(
        reply.starts_with(b"\x1b[?") && reply.ends_with(b"c"),
        "{reply:?}"
    );
}

#[test]
fn chunked_rgba_is_placed_at_the_cursor_with_its_pixels() {
    let mut terminal = terminal();
    terminal.write(b"\x1b[3;5H");
    let data = base64(&RGBA);
    let (head, tail) = data.split_at(8);
    terminal.write(format!("\x1b_Ga=T,f=32,s=3,v=2,i=7,m=1;{head}\x1b\\").as_bytes());
    terminal.write(format!("\x1b_Gm=0;{tail}\x1b\\").as_bytes());
    let image = terminal.image(7).unwrap();
    assert_eq!(
        (image.width, image.height, image.format),
        (3, 2, Format::Rgba)
    );
    assert_eq!(image.pixels, RGBA);
    let generation = image.generation;
    let list = placements(&mut terminal);
    assert_eq!(list.len(), 1);
    let p = list[0];
    assert_eq!(
        (p.image_id, p.generation, p.column, p.row),
        (7, generation, 4, 2)
    );
    // z=0 (the default) draws above the text, as in kitty.
    assert_eq!(
        (p.size, p.source, p.layer),
        ([3, 2], [0, 0, 3, 2], Layer::AboveText)
    );
    assert_eq!(p.image_size, [3, 2]);
    assert_ne!(generation, 0);
    // a=T replies OK to the first chunk's id.
    assert_eq!(replies(&mut terminal), b"\x1b_Gi=7;OK\x1b\\");
}

#[test]
fn rgb_zlib_and_png_payloads_decode() {
    let mut terminal = terminal();
    let rgb: Vec<u8> = RGBA.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    send(&mut terminal, "a=t,f=24,s=3,v=2,i=1,q=2", &rgb);
    let image = terminal.image(1).unwrap();
    assert_eq!((image.format, image.pixels), (Format::Rgb, &rgb[..]));
    let compressed = miniz_oxide::deflate::compress_to_vec_zlib(&RGBA, 6);
    send(&mut terminal, "a=t,f=32,o=z,s=3,v=2,i=2,q=2", &compressed);
    assert_eq!(terminal.image(2).unwrap().pixels, RGBA);
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, 3, 2);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&RGBA).unwrap();
    }
    send(&mut terminal, "a=t,f=100,i=3,q=2", &png);
    let image = terminal.image(3).unwrap();
    assert_eq!(
        (image.width, image.height, image.format),
        (3, 2, Format::Rgba)
    );
    assert_eq!(image.pixels, RGBA);
    // Damaged data stores nothing and reports an error.
    send(&mut terminal, "a=t,f=100,i=4", b"\x89PNG\r\n\x1a\nbroken");
    assert!(terminal.image(4).is_none());
    assert!(replies(&mut terminal).starts_with(b"\x1b_Gi=4;E"));
}

#[test]
fn cells_scale_crop_offset_and_layers() {
    let mut terminal = terminal();
    send(&mut terminal, "a=t,f=32,s=3,v=2,i=5,q=2", &RGBA);
    // Scaled to 4x3 cells.
    terminal.write(b"\x1b[1;1H\x1b_Ga=p,i=5,p=1,c=4,r=3,q=2\x1b\\");
    // Cropped to the right two pixels of the bottom row, offset in its cell.
    terminal.write(b"\x1b[5;10H\x1b_Ga=p,i=5,p=2,x=1,y=1,w=2,h=1,X=3,Y=4,z=-5,q=2\x1b\\");
    terminal.write(b"\x1b[1;20H\x1b_Ga=p,i=5,p=3,z=-1073741825,q=2\x1b\\");
    terminal.write(b"\x1b[1;30H\x1b_Ga=p,i=5,p=4,z=3,q=2\x1b\\");
    let mut list = placements(&mut terminal);
    // Drawing order: below the backgrounds, below the text, then z.
    let order: Vec<_> = list.iter().map(|p| (p.layer, p.z)).collect();
    assert_eq!(
        order,
        [
            (Layer::BelowBackground, -1_073_741_825),
            (Layer::BelowText, -5),
            (Layer::AboveText, 0),
            (Layer::AboveText, 3),
        ]
    );
    list.sort_by_key(|p| p.column);
    assert_eq!(list.len(), 4, "{list:?}");
    assert_eq!((list[0].size, list[0].layer), ([40, 60], Layer::AboveText));
    assert_eq!(list[0].z, 0);
    assert_eq!(list[1].source, [1, 1, 2, 1]);
    assert_eq!((list[1].offset, list[1].size), ([3, 4], [2, 1]));
    assert_eq!(
        (list[1].column, list[1].row, list[1].layer),
        (9, 4, Layer::BelowText)
    );
    assert_eq!(list[2].layer, Layer::BelowBackground);
    assert_eq!((list[3].layer, list[3].z), (Layer::AboveText, 3));
}

#[test]
fn deletes_by_id_placement_and_all() {
    let mut terminal = terminal();
    send(&mut terminal, "a=t,f=32,s=3,v=2,i=8,q=2", &RGBA);
    send(&mut terminal, "a=t,f=32,s=3,v=2,i=9,q=2", &RGBA);
    terminal
        .write(b"\x1b_Ga=p,i=8,p=1,q=2\x1b\\\x1b_Ga=p,i=8,p=2,q=2\x1b\\\x1b_Ga=p,i=9,q=2\x1b\\");
    assert_eq!(placements(&mut terminal).len(), 3);
    terminal.write(b"\x1b_Ga=d,d=i,i=8,p=2,q=2\x1b\\");
    assert_eq!(placements(&mut terminal).len(), 2);
    // Lowercase keeps the image data; uppercase frees it.
    terminal.write(b"\x1b_Ga=d,d=i,i=8,q=2\x1b\\");
    assert_eq!(placements(&mut terminal).len(), 1);
    assert!(terminal.image(8).is_some());
    terminal.write(b"\x1b_Ga=d,d=I,i=8,q=2\x1b\\");
    assert!(terminal.image(8).is_none());
    terminal.write(b"\x1b_Ga=d,d=A,q=2\x1b\\");
    assert!(placements(&mut terminal).is_empty());
    assert!(terminal.image(9).is_none());
}

#[test]
fn unicode_placeholders_place_by_cell() {
    let mut terminal = terminal();
    send(
        &mut terminal,
        "a=T,U=1,f=32,s=3,v=2,i=42,c=2,r=1,q=2",
        &RGBA,
    );
    assert!(placements(&mut terminal).is_empty());
    // Image 42 in the foreground colour; row 0, columns 0 and 1.
    terminal.write(
        "\x1b[2;3H\x1b[38;5;42m\u{10EEEE}\u{305}\u{305}\u{10EEEE}\u{305}\u{30D}\x1b[39m".as_bytes(),
    );
    let list = placements(&mut terminal);
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!((list[0].image_id, list[0].column, list[0].row), (42, 2, 1));
    assert_eq!(list[0].layer, Layer::BelowText);
    // Overwriting the cells removes the image with them.
    terminal.write(b"\x1b[2;3H  ");
    assert!(placements(&mut terminal).is_empty());
}

#[test]
fn images_scroll_with_text_and_stay_on_their_screen() {
    let mut terminal = terminal();
    terminal.write(b"\x1b[2;1H");
    send(&mut terminal, "a=T,f=32,s=3,v=2,i=6,c=2,r=2,q=2", &RGBA);
    assert_eq!(placements(&mut terminal)[0].row, 1);
    terminal.write(b"\x1b[10;1H\n\n");
    assert_eq!(
        placements(&mut terminal)[0].row,
        -1,
        "partly above the viewport"
    );
    terminal.write(b"\n\n\n");
    assert!(placements(&mut terminal).is_empty());
    terminal.scroll(Some(-5));
    assert_eq!(placements(&mut terminal)[0].row, 1);
    terminal.scroll(None);
    terminal.write(b"\x1b[?1049h");
    assert!(placements(&mut terminal).is_empty());
    terminal.write(b"\x1b[?1049l");
    terminal.scroll(Some(-5));
    assert_eq!(placements(&mut terminal).len(), 1);
}

#[test]
fn cell_size_measures_images() {
    let mut terminal = terminal();
    terminal.write(b"\x1b[16t\x1b[14t");
    assert_eq!(replies(&mut terminal), b"\x1b[6;20;10t\x1b[4;200;400t");
    assert!(!terminal.set_cell_pixels(CELL.0, CELL.1).unwrap());
    // 25x45 pixels covers 3x3 cells of 10x20.
    send(
        &mut terminal,
        "a=T,f=32,s=25,v=45,i=11,q=2",
        &[0; 25 * 45 * 4],
    );
    let (cols, rows) = terminal.size().unwrap();
    assert_eq!((cols, rows), (40, 10));
    let (column, row) = terminal.cursor_position().unwrap();
    // Kitty leaves the cursor after the image's last column, on its last row.
    assert_eq!((column, row), (3, 2));
    assert!(terminal.set_cell_pixels(5, 10).unwrap());
    terminal.write(b"\x1b[16t");
    assert_eq!(replies(&mut terminal), b"\x1b[6;10;5t");
}

#[test]
fn file_and_temporary_file_media() {
    let directory = std::env::temp_dir().join(format!("v7-kitty-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let directory = directory.canonicalize().unwrap();
    let file = directory.join("plain.rgba");
    std::fs::write(&file, RGBA).unwrap();
    let mut terminal = terminal();
    send(
        &mut terminal,
        "a=t,t=f,f=32,s=3,v=2,i=21,q=2",
        file.to_str().unwrap().as_bytes(),
    );
    assert_eq!(terminal.image(21).unwrap().pixels, RGBA);
    assert!(file.exists(), "t=f leaves the file");
    let temporary = directory.join("tty-graphics-protocol-test.rgba");
    std::fs::write(&temporary, RGBA).unwrap();
    // Refused until a temporary directory is configured.
    send(
        &mut terminal,
        "a=t,t=t,f=32,s=3,v=2,i=22,q=1",
        temporary.to_str().unwrap().as_bytes(),
    );
    assert!(terminal.image(22).is_none());
    terminal
        .set_image_media(Media {
            file: true,
            temporary_directory: directory.to_str(),
            shared_memory: true,
        })
        .unwrap();
    send(
        &mut terminal,
        "a=t,t=t,f=32,s=3,v=2,i=23,q=2",
        temporary.to_str().unwrap().as_bytes(),
    );
    assert_eq!(terminal.image(23).unwrap().pixels, RGBA);
    assert!(!temporary.exists(), "t=t deletes the file");
    // A temporary file must carry the protocol's name.
    let misnamed = directory.join("other.rgba");
    std::fs::write(&misnamed, RGBA).unwrap();
    send(
        &mut terminal,
        "a=t,t=t,f=32,s=3,v=2,i=24,q=2",
        misnamed.to_str().unwrap().as_bytes(),
    );
    assert!(terminal.image(24).is_none());
    // Without the file medium, t=f is refused.
    terminal.set_image_media(Media::default()).unwrap();
    send(
        &mut terminal,
        "a=t,t=f,f=32,s=3,v=2,i=25,q=2",
        file.to_str().unwrap().as_bytes(),
    );
    assert!(terminal.image(25).is_none());
    std::fs::remove_dir_all(&directory).unwrap();
}
