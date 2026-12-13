use super::*;

fn space(value: &[u8], objects: &BTreeMap<u32, Vec<u8>>) -> Option<ScanColorSpace> {
    let mut dict = b"<< /ColorSpace ".to_vec();
    dict.extend_from_slice(value);
    dict.extend_from_slice(b" >>");
    scan_color_space(&dict, objects)
}

#[test]
fn resolves_quartz_indexed_icc_palettes_and_indirect_device_spaces() {
    let objects = BTreeMap::from([
        (8, b"[ /Indexed 9 0 R 1 <ff00> ]".to_vec()),
        (9, b"[ /ICCBased 10 0 R ]".to_vec()),
        (
            10,
            b"<< /Name /Profile /N 1 /Length 0 >>\nstream\n\nendstream".to_vec(),
        ),
        (11, b"/DeviceRGB".to_vec()),
    ]);
    assert_eq!(
        space(b"8 0 R", &objects),
        Some(ScanColorSpace::Indexed(vec![255, 0]))
    );
    assert_eq!(space(b"11 0 R", &objects), Some(ScanColorSpace::Direct(3)));
    assert_eq!(space(b"9 0 R", &objects), Some(ScanColorSpace::Direct(1)));
}

#[test]
fn resolves_literal_hex_and_compressed_stream_palettes() {
    use std::io::Write;
    let objects = BTreeMap::new();
    assert_eq!(
        space(br"[/Indexed /DeviceGray 1 (\377\000)]", &objects),
        Some(ScanColorSpace::Indexed(vec![255, 0]))
    );
    assert_eq!(
        space(b"[/Indexed /DeviceRGB 1 <ff0000 00ff00>]", &objects),
        Some(ScanColorSpace::Indexed(vec![77, 149]))
    );
    assert_eq!(
        space(b"[/Indexed /DeviceCMYK 1 <00000000 000000ff>]", &objects),
        Some(ScanColorSpace::Indexed(vec![255, 0]))
    );
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&[255, 0]).unwrap();
    let bytes = encoder.finish().unwrap();
    let mut stream = format!(
        "<< /Length {} /Filter /FlateDecode >>\nstream\n",
        bytes.len()
    )
    .into_bytes();
    stream.extend(bytes);
    stream.extend(b"\nendstream");
    let objects = BTreeMap::from([(4, stream), (5, br"(\377\000)".to_vec())]);
    for id in [4, 5] {
        assert_eq!(
            space(
                format!("[/Indexed /DeviceGray 1 {id} 0 R]").as_bytes(),
                &objects
            ),
            Some(ScanColorSpace::Indexed(vec![255, 0]))
        );
    }
}

#[test]
fn rejects_invalid_oversized_and_cyclic_palette_values() {
    let objects = BTreeMap::from([(1, b"2 0 R".to_vec()), (2, b"1 0 R".to_vec())]);
    for value in [
        b"1 0 R".as_slice(),
        b"[/Indexed /DeviceGray 256 <00>]",
        b"[/Indexed /DeviceGray -1 <00>]",
        b"[/Indexed /DeviceRGB 1 <ff00>]",
        b"[/Indexed /Unknown 1 <ff00>]",
        b"[/Indexed /DeviceGray 1 1 0 R]",
        b"[/Indexed /DeviceGray 1 <ff00>",
        b"[/Indexed /DeviceGray 1 <zz00>]",
    ] {
        assert!(space(value, &objects).is_none(), "{value:?}");
    }
    let large = format!("[/Indexed /DeviceGray 1 <{}>]", "ff".repeat(1025));
    assert!(space(large.as_bytes(), &objects).is_none());
    let odd_large = format!("[/Indexed /DeviceGray 1 <{}f>]", "ff".repeat(1024));
    assert!(space(odd_large.as_bytes(), &objects).is_none());
    let nested = format!("{}0{}", "[".repeat(20), "]".repeat(20));
    assert!(space(nested.as_bytes(), &objects).is_none());
}

#[test]
fn palette_strings_obey_pdf_escapes_comments_and_odd_hex_padding() {
    let objects = BTreeMap::new();
    assert_eq!(
        space(
            b"[/Ind#65xed % comment\n /DeviceGray 1 <f f 0 0>]",
            &objects
        ),
        Some(ScanColorSpace::Indexed(vec![255, 0]))
    );
    assert_eq!(
        space(b"[/Indexed /DeviceGray 0 <f>]", &objects),
        Some(ScanColorSpace::Indexed(vec![240]))
    );
    assert_eq!(
        space(b"[/Indexed /DeviceGray 1 <ff\x0000>]", &objects),
        Some(ScanColorSpace::Indexed(vec![255, 0]))
    );
    assert_eq!(
        space(br"[/Indexed /DeviceGray 1 (\(\))]", &objects),
        Some(ScanColorSpace::Indexed(vec![b'(', b')']))
    );
}
