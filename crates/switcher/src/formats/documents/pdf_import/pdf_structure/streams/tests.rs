use super::*;

#[test]
fn compact_indirect_lengths_end_at_pdf_delimiters_and_comments() {
    let objects = BTreeMap::from([(312, b"\r28485\r".to_vec())]);
    for dict in [
        b"<</Length 312 0 R/Filter/CCITTFaxDecode>>".as_slice(),
        b"<</Length 312 0 R>>",
        b"<</Length 312 0 R% comment\r/Filter/CCITTFaxDecode>>",
        b"<</Length 312 % object\n 0 % generation\r R/Filter/CCITTFaxDecode>>",
        b"<</Length\x00312\x000\x00R/Filter/CCITTFaxDecode>>",
    ] {
        assert_eq!(
            extract_stream_length(dict, &objects),
            Some(28485),
            "{dict:?}"
        );
    }
}

#[test]
fn direct_lengths_and_length_key_boundaries_are_preserved() {
    let objects = BTreeMap::new();
    for dict in [
        b"<</Length 4/Filter/FlateDecode>>".as_slice(),
        b"<</Length 4>>",
        b"<</Length1 99/Length 4>>",
    ] {
        assert_eq!(extract_stream_length(dict, &objects), Some(4));
    }
    assert_eq!(extract_stream_length(b"<</Length1 99>>", &objects), None);
    assert_eq!(extract_stream_length(b"<</Length -1>>", &objects), None);
}

#[test]
fn malformed_references_are_not_interpreted_as_object_sized_streams() {
    let objects = BTreeMap::from([(312, b"not an integer 42".to_vec())]);
    for dict in [
        b"<</Length 312 0 R>>".as_slice(),
        b"<</Length 312 0 Rubbish>>",
        b"<</Length 313 0 R>>",
        b"<</Length 4294967608 0 R>>",
    ] {
        assert_eq!(extract_stream_length(dict, &objects), None);
    }
}

#[test]
fn indirect_length_keeps_binary_endstream_bytes_and_resource_limits() {
    let payload = b"\0endstream\xffextra bytes";
    let mut body = b"<</Length 3 0 R/Type/XObject>>stream\r\n".to_vec();
    body.extend_from_slice(payload);
    body.extend_from_slice(b"\r\nendstream");
    let objects = BTreeMap::from([(3, payload.len().to_string().into_bytes())]);
    assert_eq!(
        extract_stream_limited(&body, &objects, payload.len()),
        Some(payload.to_vec())
    );
    assert_eq!(
        extract_stream_limited(&body, &objects, payload.len() - 1),
        None
    );
}

#[test]
fn compact_indirect_flate_stream_is_not_truncated_at_the_reference_id() {
    use std::io::Write;
    let content = b"q\r\n612 0 0 792 0 0 cm /Im1 Do\r\nQ\r\n";
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(content).unwrap();
    let compressed = encoder.finish().unwrap();
    let limit = compressed.len().max(content.len());
    let objects = BTreeMap::from([(3, compressed.len().to_string().into_bytes())]);
    let mut body = b"<</Length 3 0 R/Filter/FlateDecode>>stream\r\n".to_vec();
    body.extend(compressed);
    body.extend_from_slice(b"\r\nendstream");
    assert_eq!(
        extract_stream_limited(&body, &objects, limit),
        Some(content.to_vec())
    );
}
