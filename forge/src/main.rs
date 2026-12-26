//! Makes .mila files.

mod bake;
mod clay;
mod colour;
mod encode;
mod fit;
mod make;
mod moves;
mod puff;
mod rig;
mod slim;
mod smooth;
mod trace;

use clay::{Clay, Picture};
use milanima::Model;
use std::path::Path;

const HELP: &str =
    "forge make <shapes.clay> <out.mila> [--quick]          rig, light and pack shapes from the studio
forge puff <picture.png> <places.txt> <out.mila>       make a figure from one flat picture
forge show <file.mila>                                 say what is in a file";

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let quick = words.iter().any(|w| w == "--quick");
    let words: Vec<&str> = words.iter().map(String::as_str).filter(|w| *w != "--quick").collect();
    let done = match words[..] {
        ["make", from, to] => read(from).and_then(|data| {
            let clay = Clay::read(&data).map_err(|e| format!("{from}: {e}"))?;
            finish(clay, to, quick)
        }),
        ["puff", picture, places, to] => puffed(picture, places, to, quick),
        ["show", from] => read(from).and_then(|data| show(&data)),
        _ => Err(HELP.into()),
    };
    if let Err(trouble) = done {
        eprintln!("{trouble}");
        std::process::exit(1);
    }
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn puffed(picture: &str, places: &str, to: &str, quick: bool) -> Result<(), String> {
    let list = String::from_utf8(read(places)?).map_err(|_| format!("{places} is not text"))?;
    let clay = puff::puff(&open_picture(picture)?, &list).map_err(|e| format!("{places}: {e}"))?;
    finish(clay, to, quick)
}

fn open_picture(path: &str) -> Result<Picture, String> {
    let trouble = |e: png::DecodingError| format!("{path}: {e}");
    let mut decoder = png::Decoder::new(std::io::Cursor::new(read(path)?));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().map_err(trouble)?;
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).map_err(trouble)?;
    pixels.truncate(info.buffer_size());
    if info.color_type == png::ColorType::GrayscaleAlpha {
        pixels = pixels.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect();
    }
    let name = Path::new(path).file_stem().unwrap().to_string_lossy().into_owned();
    Ok(Picture { name, repeats: false, width: info.width, height: info.height, pixels })
}

fn finish(clay: Clay, to: &str, quick: bool) -> Result<(), String> {
    let model = make::make(clay, &make::Options { quick })?;
    let data = encode::encode(&model);
    // What cannot be read back is not worth writing.
    Model::read(&data).map_err(|e| format!("the file came out wrong: {e}"))?;
    let packed = encode::pack(&data);
    if let Some(folder) = Path::new(to).parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("{to}: {e}"))?;
    }
    std::fs::write(to, &packed).map_err(|e| format!("{to}: {e}"))?;
    println!("{to}");
    show(&packed)
}

fn show(file: &[u8]) -> Result<(), String> {
    let data = if file.starts_with(&[0x1f, 0x8b]) {
        let mut out = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(file), &mut out)
            .map_err(|e| e.to_string())?;
        out
    } else {
        file.to_vec()
    };
    let model = Model::read(&data)?;
    let vertices: usize = model.meshes.iter().map(|m| m.positions.len()).sum();
    let triangles: usize = model.meshes.iter().map(|m| m.indices.len() / 3).sum();
    println!(
        "  {}: {} KB zipped, {} KB open",
        model.name,
        file.len().div_ceil(1024),
        data.len().div_ceil(1024)
    );
    println!(
        "  {vertices} vertices, {triangles} triangles, {} meshes, {} nodes",
        model.meshes.len(),
        model.nodes.len()
    );
    let size = model.high - model.low;
    println!("  {:.2} x {:.2} x {:.2} m", size.x, size.y, size.z);
    for (tag, bytes) in encode::sizes(&data) {
        println!("  {tag} {:>8.1} KB", bytes as f32 / 1024.0);
    }
    for mesh in &model.meshes {
        println!("  {}: {} vertices, {} triangles", mesh.name, mesh.positions.len(), mesh.indices.len() / 3);
    }
    for clip in &model.clips {
        let keys: usize = clip.curves.iter().map(|c| c.frames.len()).sum();
        println!("  {} {:.1} s, {} curves, {keys} keys", clip.name, clip.seconds, clip.curves.len());
    }
    Ok(())
}
