//! Bench helper: renders every SVG in a folder to PNG at one size, like an export from a design tool.
//! cargo run --release --example rasterize -- IN_DIR OUT_DIR SIZE
use resvg::{tiny_skia, usvg};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let size: u32 = a[2].parse().unwrap();
    std::fs::create_dir_all(&a[1]).unwrap();
    for e in std::fs::read_dir(&a[0]).unwrap().flatten() {
        let p = e.path();
        if p.extension().is_none_or(|x| x != "svg") {
            continue;
        }
        let tree = usvg::Tree::from_data(&std::fs::read(&p).unwrap(), &Default::default(), &Default::default()).unwrap();
        let s = size as f32 / tree.size().width();
        let mut pix = tiny_skia::Pixmap::new(size, size).unwrap();
        resvg::render(&tree, tiny_skia::Transform::from_scale(s, s), &mut pix.as_mut());
        pix.save_png(std::path::Path::new(&a[1]).join(p.with_extension("png").file_name().unwrap())).unwrap();
    }
}
