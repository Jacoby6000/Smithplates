//! Match Java UUID.nameUUIDFromBytes for deterministic integration test data.
//! The input is the UTF-8 name alone, without a namespace UUID.

pub(super) fn sample(suffix: &str) -> String {
    let mut data = format!("integration-{suffix}").into_bytes();
    let bits = (data.len() as u64) * 8;
    data.push(0x80);
    data.resize((data.len() + 8).next_multiple_of(64) - 8, 0);
    data.extend(bits.to_le_bytes());

    // RFC 1321, section 3.4.
    const ROTATE: [[u32; 4]; 4] = [
        [7, 12, 17, 22],
        [5, 9, 14, 20],
        [4, 11, 16, 23],
        [6, 10, 15, 21],
    ];
    let mut state = [0x67452301_u32, 0xefcdab89, 0x98badcfe, 0x10325476];
    for block in data.as_chunks::<64>().0 {
        let [mut a, mut b, mut c, mut d] = state;
        for i in 0..64 {
            let (f, k) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((b & d) | (c & !d), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let word = u32::from_le_bytes(block[4 * k..4 * k + 4].try_into().unwrap());
            let t = (((i + 1) as f64).sin().abs() * 4294967296.0) as u32;
            let sum = a.wrapping_add(f).wrapping_add(word).wrapping_add(t);
            let next = b.wrapping_add(sum.rotate_left(ROTATE[i / 16][i % 4]));
            [a, b, c, d] = [d, next, b, c];
        }
        for (word, delta) in state.iter_mut().zip([a, b, c, d]) {
            *word = word.wrapping_add(delta);
        }
    }
    let mut bytes = state.map(u32::to_le_bytes).as_flattened().to_vec();
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}
