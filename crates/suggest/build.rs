use miniz_oxide::deflate::compress_to_vec_zlib;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

fn main() -> io::Result<()> {
    let source = Path::new("assets/spelling");
    let names = Path::new("assets/names/names.txt");
    println!("cargo:rerun-if-changed={}", source.display());
    println!("cargo:rerun-if-changed={}", names.display());
    let out = env::var_os("OUT_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("Cargo did not provide OUT_DIR"))?;
    fs::write(
        out.join("names.zlib"),
        compress_to_vec_zlib(&fs::read(names)?, 9),
    )?;
    for category in fs::read_dir(source)? {
        let category = category?;
        if !category.file_type()?.is_dir() {
            continue;
        }
        let output = out.join(category.file_name());
        fs::create_dir_all(&output)?;
        for shard in fs::read_dir(category.path())? {
            let shard = shard?;
            let path = shard.path();
            if path.extension().is_some_and(|extension| extension == "txt") {
                let compressed = compress_to_vec_zlib(&encode_prefixes(&fs::read(path)?), 9);
                fs::write(
                    output.join(shard.file_name()).with_extension("zlib"),
                    compressed,
                )?;
            }
        }
    }
    Ok(())
}

// Each record holds two unsigned base-128 lengths followed by the suffix
// bytes. Line endings are included so decoding reproduces the source exactly.
fn encode_prefixes(text: &[u8]) -> Vec<u8> {
    let mut packed = Vec::new();
    let mut previous = &[][..];
    for line in text.split_inclusive(|&byte| byte == b'\n') {
        let prefix = previous
            .iter()
            .zip(line)
            .take_while(|(a, b)| a == b)
            .count();
        let suffix = &line[prefix..];
        write_length(&mut packed, prefix);
        write_length(&mut packed, suffix.len());
        packed.extend_from_slice(suffix);
        previous = line;
    }
    packed
}

fn write_length(output: &mut Vec<u8>, mut length: usize) {
    while length >= 128 {
        output.push((length as u8 & 0x7f) | 0x80);
        length >>= 7;
    }
    output.push(length as u8);
}
