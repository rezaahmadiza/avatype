//! Ogg Opus (Telegram and WhatsApp voice messages) repacked as WebM: Windows decodes Opus, but often cannot open Ogg.

/// The packets of the first Opus stream: its header, its tags, then audio. None: not Ogg Opus.
fn packets(b: &[u8]) -> Option<Vec<Vec<u8>>> {
    let (mut at, mut serial, mut out, mut part) = (0, None, Vec::new(), Vec::new());
    while let Some(h) = b.get(at..at + 27) {
        if &h[..4] != b"OggS" { break }
        let segs = b.get(at + 27..at + 27 + h[26] as usize)?;
        let mut p = at + 27 + segs.len();
        let mine = match serial {
            None if b.get(p..p + 8) == Some(b"OpusHead") => { serial = Some(h[14..18].to_vec()); true }
            None => false,
            Some(ref s) => h[14..18] == s[..],
        };
        if h[5] & 1 == 0 { part.clear() } // not a continued packet
        for &n in segs {
            let end = (p + n as usize).min(b.len()); // a cut-off download still gives what it has
            if mine {
                part.extend_from_slice(&b[p.min(end)..end]);
                if n < 255 { out.push(std::mem::take(&mut part)) }
            }
            p += n as usize;
        }
        at = p;
    }
    (out.len() > 2).then_some(out)
}

/// Length of an Opus packet, in 48 kHz samples.
fn samples(p: &[u8]) -> u64 {
    let Some(&toc) = p.first() else { return 0 };
    let c = (toc >> 3) as u64;
    let frame = match c { 0..12 => [480, 960, 1920, 2880][c as usize % 4], 12..16 => [480, 960][c as usize % 2], _ => 120 << (c % 4) };
    frame * match toc & 3 { 0 => 1, 3 => p.get(1).map_or(0, |n| n & 63) as u64, _ => 2 }
}

/// An EBML element with an 8-byte size.
fn el(id: u32, body: &[u8]) -> Vec<u8> {
    let mut v: Vec<u8> = id.to_be_bytes().into_iter().skip_while(|&b| b == 0).collect();
    v.extend((body.len() as u64 | 1 << 56).to_be_bytes());
    v.extend_from_slice(body);
    v
}
fn num(id: u32, n: u64) -> Vec<u8> { el(id, &n.to_be_bytes()) }

pub fn to_webm(ogg: &[u8]) -> Option<Vec<u8>> {
    let pk = packets(ogg)?;
    let head = &pk[0];
    let (channels, skip) = (*head.get(9)? as u64, u16::from_le_bytes([*head.get(10)?, *head.get(11)?]) as u64);
    let audio = &pk[2..];
    let total: u64 = audio.iter().map(|p| samples(p)).sum();
    let mut out = el(0x1A45DFA3, &[num(0x4286, 1), num(0x42F7, 1), num(0x42F2, 4), num(0x42F3, 8), el(0x4282, b"webm"), num(0x4287, 4), num(0x4285, 2)].concat());
    let info = el(0x1549A966, &[num(0x2AD7B1, 1_000_000), el(0x4489, &(total as f64 / 48.0).to_be_bytes()), el(0x4D80, b"VoiceTyper"), el(0x5741, b"VoiceTyper")].concat());
    let sound = el(0xE1, &[el(0xB5, &48000f64.to_be_bytes()), num(0x9F, channels)].concat());
    let track = el(0xAE, &[num(0xD7, 1), num(0x73C5, 1), num(0x83, 2), el(0x86, b"A_OPUS"), num(0x56AA, skip * 1_000_000 / 48), num(0x56BB, 80_000_000), el(0x63A2, head), sound].concat());
    let mut segment = [info, el(0x1654AE6B, &track)].concat();
    let (mut t, mut start, mut blocks) = (0u64, 0u64, Vec::new());
    for p in audio {
        if t / 48 - start >= 5000 {
            segment.extend(el(0x1F43B675, &[num(0xE7, start), std::mem::take(&mut blocks)].concat()));
            start = t / 48;
        }
        let at = ((t / 48 - start) as i16).to_be_bytes();
        blocks.extend(el(0xA3, &[&[0x81, at[0], at[1], 0x80], p.as_slice()].concat())); // track 1, key frame
        t += samples(p);
    }
    segment.extend(el(0x1F43B675, &[num(0xE7, start), blocks].concat()));
    out.extend(el(0x18538067, &segment));
    Some(out)
}
