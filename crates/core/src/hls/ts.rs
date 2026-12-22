//! Membungkus ulang suara HLS dari YouTube ke MPEG-TS.
//!
//! YouTube mengirim suara HLS sebagai "packed audio" Apple: tiap segmen
//! diawali tanda ID3 berisi waktu, lalu bingkai AAC berformat ADTS. Pemutar
//! bawaan Windows tidak menerima bentuk itu, tetapi menerima AAC yang sama di
//! dalam MPEG-TS. Di sini bingkainya dipindahkan apa adanya ke paket-paket TS
//! dengan waktu dari tanda ID3, jadi suaranya tidak didekode maupun
//! dikompres ulang dan tetap sejajar dengan gambarnya.

/// Panjang satu paket MPEG-TS.
const PACKET: usize = 188;
const SYNC: u8 = 0x47;

/// Nomor aliran di dalam TS.
const PID_PAT: u16 = 0x0000;
const PID_PMT: u16 = 0x1000;
const PID_AUDIO: u16 = 0x0101;

/// Jenis aliran AAC berformat ADTS di tabel PMT.
const STREAM_ADTS: u8 = 0x0F;

/// Bingkai AAC per paket PES. Tujuh bingkai kira-kira 0,16 detik.
const FRAMES_PER_PES: usize = 7;

/// Contoh suara per blok AAC.
const SAMPLES_PER_BLOCK: u64 = 1024;

/// Detak jam MPEG per detik.
const CLOCK: u64 = 90_000;
/// Waktu MPEG hanya 33 bit, lalu berulang dari nol.
const CLOCK_MASK: u64 = (1 << 33) - 1;
/// Jam aliran (PCR) dibuat sedikit lebih awal dari waktu tampil suaranya.
const PCR_LEAD: u64 = CLOCK / 10;

/// Pemilik bingkai ID3 yang berisi waktu segmen.
const TIMESTAMP_OWNER: &[u8] = b"com.apple.streaming.transportStreamTimestamp\0";

/// Mengubah satu segmen packed audio menjadi segmen MPEG-TS. `None` kalau
/// segmennya tidak diawali tanda ID3 berwaktu atau tidak memuat bingkai ADTS.
pub fn wrap(segment: &[u8]) -> Option<Vec<u8>> {
    let (start, audio) = split_id3(segment)?;
    let frames = adts_frames(audio);
    let rate = frames.first()?.rate;

    let mut out = Vec::with_capacity(segment.len() + segment.len() / 8 + 4 * PACKET);
    out.extend_from_slice(&table_packet(PID_PAT, &pat()));
    out.extend_from_slice(&table_packet(PID_PMT, &pmt()));

    let mut counter = 0u8;
    let mut blocks = 0u64;
    for group in frames.chunks(FRAMES_PER_PES) {
        let time = (start + blocks * SAMPLES_PER_BLOCK * CLOCK / rate) & CLOCK_MASK;
        blocks += group.iter().map(|frame| frame.blocks).sum::<u64>();
        let bytes: usize = group.iter().map(|frame| frame.data.len()).sum();
        let mut pes = pes_header(time, bytes);
        group.iter().for_each(|frame| pes.extend_from_slice(frame.data));
        packetize(&mut out, &pes, time.wrapping_sub(PCR_LEAD) & CLOCK_MASK, &mut counter);
    }
    Some(out)
}

/// Waktu mulai dari tanda ID3 di depan segmen, dan isi segmen sesudahnya.
fn split_id3(segment: &[u8]) -> Option<(u64, &[u8])> {
    let mut rest = segment;
    let mut start = None;
    while rest.len() >= 10 && &rest[..3] == b"ID3" {
        let size = syncsafe(&rest[6..10]);
        let footer = if rest[5] & 0x10 != 0 { 10 } else { 0 };
        let tag = rest.get(10..10 + size)?;
        start = start.or_else(|| timestamp(tag, rest[3]));
        rest = rest.get(10 + size + footer..)?;
    }
    Some((start?, rest))
}

/// Mencari waktu segmen di antara bingkai-bingkai tanda ID3 versi `version`.
fn timestamp(tag: &[u8], version: u8) -> Option<u64> {
    let mut rest = tag;
    while rest.len() >= 10 && rest[0] != 0 {
        let size = if version >= 4 {
            syncsafe(&rest[4..8])
        } else {
            rest[4..8].iter().fold(0usize, |total, byte| (total << 8) | usize::from(*byte))
        };
        let body = rest.get(10..10usize.checked_add(size)?)?;
        if &rest[..4] == b"PRIV"
            && let Some(value) = body.strip_prefix(TIMESTAMP_OWNER)
            && let Ok(bytes) = <[u8; 8]>::try_from(value)
        {
            return Some(u64::from_be_bytes(bytes) & CLOCK_MASK);
        }
        rest = &rest[10 + size..];
    }
    None
}

/// Bilangan ID3 yang tiap bytenya hanya memakai tujuh bit.
fn syncsafe(bytes: &[u8]) -> usize {
    bytes.iter().fold(0, |total, byte| (total << 7) | usize::from(byte & 0x7F))
}

struct Frame<'a> {
    data: &'a [u8],
    /// Contoh suara per detik.
    rate: u64,
    /// Blok berisi 1024 contoh di dalam bingkai ini, hampir selalu satu.
    blocks: u64,
}

/// Memotong aliran ADTS menjadi bingkai. Berhenti di bingkai pertama yang
/// tidak utuh.
fn adts_frames(audio: &[u8]) -> Vec<Frame<'_>> {
    const RATES: [u64; 13] =
        [96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000, 7_350];
    let mut frames = Vec::new();
    let mut rest = audio;
    while rest.len() >= 7 && rest[0] == 0xFF && rest[1] & 0xF6 == 0xF0 {
        let length = (usize::from(rest[3] & 0x03) << 11) | (usize::from(rest[4]) << 3) | (usize::from(rest[5]) >> 5);
        let Some(&rate) = RATES.get(usize::from((rest[2] >> 2) & 0x0F)) else { break };
        if length < 7 || length > rest.len() {
            break;
        }
        frames.push(Frame { data: &rest[..length], rate, blocks: u64::from(rest[6] & 0x03) + 1 });
        rest = &rest[length..];
    }
    frames
}

/// Kepala paket PES untuk `payload` byte suara yang mulai terdengar di `time`.
fn pes_header(time: u64, payload: usize) -> Vec<u8> {
    let length = payload + 8;
    let length = u16::try_from(length).unwrap_or(0).to_be_bytes();
    let mut header = Vec::with_capacity(14 + payload);
    header.extend_from_slice(&[0x00, 0x00, 0x01, 0xC0, length[0], length[1], 0x80, 0x80, 0x05]);
    header.extend_from_slice(&[
        0x21 | ((time >> 29) & 0x0E) as u8,
        (time >> 22) as u8,
        0x01 | ((time >> 14) & 0xFE) as u8,
        (time >> 7) as u8,
        0x01 | ((time << 1) & 0xFE) as u8,
    ]);
    header
}

/// Memecah satu paket PES menjadi paket-paket TS. Paket pertama membawa jam
/// aliran `clock`, paket terakhir diisi bantalan sampai penuh.
fn packetize(out: &mut Vec<u8>, pes: &[u8], clock: u64, counter: &mut u8) {
    let mut rest = pes;
    let mut first = true;
    while !rest.is_empty() {
        // Isi kolom adaptasi sesudah byte panjangnya.
        let mut adaptation: Vec<u8> = Vec::new();
        if first {
            adaptation.push(0x50);
            adaptation.extend_from_slice(&[
                (clock >> 25) as u8,
                (clock >> 17) as u8,
                (clock >> 9) as u8,
                (clock >> 1) as u8,
                (((clock & 1) << 7) as u8) | 0x7E,
                0x00,
            ]);
        }
        let space = PACKET - 4 - if adaptation.is_empty() { 0 } else { adaptation.len() + 1 };
        let take = rest.len().min(space);
        let missing = space - take;
        let mut adaptation_bytes = Vec::new();
        if !adaptation.is_empty() || missing > 0 {
            // Tanpa kolom adaptasi, satu byte kurang ditutup byte panjang
            // bernilai nol. Selebihnya butuh byte tanda lalu bantalan.
            let mut stuffing = missing;
            if adaptation.is_empty() {
                stuffing -= 1;
                if stuffing > 0 {
                    adaptation.push(0x00);
                    stuffing -= 1;
                }
            }
            adaptation.resize(adaptation.len() + stuffing, 0xFF);
            adaptation_bytes.push(adaptation.len() as u8);
            adaptation_bytes.extend_from_slice(&adaptation);
        }

        let control = if adaptation_bytes.is_empty() { 0x10 } else { 0x30 };
        out.extend_from_slice(&header(PID_AUDIO, first, control, *counter));
        out.extend_from_slice(&adaptation_bytes);
        out.extend_from_slice(&rest[..take]);
        *counter = (*counter + 1) & 0x0F;
        rest = &rest[take..];
        first = false;
    }
}

fn header(pid: u16, start: bool, control: u8, counter: u8) -> [u8; 4] {
    [SYNC, (if start { 0x40 } else { 0x00 }) | (pid >> 8) as u8, pid as u8, control | counter]
}

/// Satu paket TS berisi satu tabel, ditutup CRC dan bantalan.
fn table_packet(pid: u16, table: &[u8]) -> [u8; PACKET] {
    let mut packet = [0xFF; PACKET];
    packet[..4].copy_from_slice(&header(pid, true, 0x10, 0));
    packet[4] = 0x00;
    let end = 5 + table.len();
    packet[5..end].copy_from_slice(table);
    packet[end..end + 4].copy_from_slice(&crc32(table).to_be_bytes());
    packet
}

/// Tabel program: satu program, dijelaskan di [`PID_PMT`].
fn pat() -> Vec<u8> {
    vec![0x00, 0xB0, 0x0D, 0x00, 0x01, 0xC1, 0x00, 0x00, 0x00, 0x01, 0xE0 | (PID_PMT >> 8) as u8, PID_PMT as u8]
}

/// Isi program: satu aliran AAC, yang juga membawa jamnya.
fn pmt() -> Vec<u8> {
    let pid = [0xE0 | (PID_AUDIO >> 8) as u8, PID_AUDIO as u8];
    vec![
        0x02,
        0xB0,
        0x12,
        0x00,
        0x01,
        0xC1,
        0x00,
        0x00,
        pid[0],
        pid[1],
        0xF0,
        0x00,
        STREAM_ADTS,
        pid[0],
        pid[1],
        0xF0,
        0x00,
    ]
}

/// CRC-32 yang dipakai tabel MPEG.
fn crc32(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0xFFFF_FFFF, |crc, byte| {
        (0..8).fold(crc ^ (u32::from(*byte) << 24), |crc, _| {
            if crc & 0x8000_0000 != 0 { (crc << 1) ^ 0x04C1_1DB7 } else { crc << 1 }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bingkai ADTS 44,1 kHz stereo berisi `payload` byte.
    fn adts(payload: usize, fill: u8) -> Vec<u8> {
        let length = payload + 7;
        let mut frame = vec![
            0xFF,
            0xF1,
            0x50,
            0x80 | (length >> 11) as u8,
            (length >> 3) as u8,
            ((length << 5) as u8) | 0x1F,
            0xFC,
        ];
        frame.resize(length, fill);
        frame
    }

    fn id3(time: u64) -> Vec<u8> {
        let body = [TIMESTAMP_OWNER, &time.to_be_bytes()].concat();
        let mut tag = b"ID3\x04\x00\x00\x00\x00\x00".to_vec();
        tag.push((body.len() + 10) as u8);
        tag.extend_from_slice(b"PRIV\x00\x00\x00");
        tag.push(body.len() as u8);
        tag.extend_from_slice(&[0, 0]);
        tag.extend_from_slice(&body);
        tag
    }

    /// Membaca balik TS buatan sendiri: waktu tiap PES dan isi suaranya.
    fn unwrap(ts: &[u8]) -> (Vec<u64>, Vec<u8>) {
        assert_eq!(ts.len() % PACKET, 0, "panjang TS kelipatan 188");
        let (mut times, mut audio, mut counter) = (Vec::new(), Vec::new(), 0u8);
        for packet in ts.chunks(PACKET) {
            assert_eq!(packet[0], SYNC);
            let pid = (u16::from(packet[1] & 0x1F) << 8) | u16::from(packet[2]);
            if pid != PID_AUDIO {
                continue;
            }
            assert_eq!(packet[3] & 0x0F, counter, "penghitung paket berurutan");
            counter = (counter + 1) & 0x0F;
            let mut at = 4;
            if packet[3] & 0x20 != 0 {
                at += 1 + usize::from(packet[4]);
            }
            let mut body = &packet[at..];
            if packet[1] & 0x40 != 0 {
                assert_eq!(&body[..4], &[0, 0, 1, 0xC0]);
                let t = &body[9..14];
                times.push(
                    (u64::from(t[0] & 0x0E) << 29)
                        | (u64::from(t[1]) << 22)
                        | (u64::from(t[2] & 0xFE) << 14)
                        | (u64::from(t[3]) << 7)
                        | (u64::from(t[4]) >> 1),
                );
                body = &body[14..];
            }
            audio.extend_from_slice(body);
        }
        (times, audio)
    }

    #[test]
    fn audio_survives_the_wrapping() {
        // Panjang bingkai dibuat beragam supaya paket terakhir tiap PES
        // kebagian semua kemungkinan bantalan.
        for extra in 0..190 {
            let frames: Vec<Vec<u8>> = (0..15).map(|n| adts(100 + extra + n * 7, n as u8)).collect();
            let segment = [id3(900_000), frames.concat()].concat();
            let ts = wrap(&segment).expect("segmen dikenal");
            let (times, audio) = unwrap(&ts);
            assert_eq!(audio, frames.concat(), "isi suara utuh, bantalan {extra}");
            assert_eq!(times.len(), 3, "15 bingkai jadi 3 PES");
            assert_eq!(times[0], 900_000);
            assert_eq!(times[1], 900_000 + 7 * 1024 * 90_000 / 44_100);
        }
    }

    #[test]
    fn time_wraps_at_33_bits() {
        let segment = [id3(CLOCK_MASK - 10), (0..8).flat_map(|n| adts(50, n)).collect()].concat();
        let (times, _) = unwrap(&wrap(&segment).unwrap());
        assert_eq!(times[0], CLOCK_MASK - 10);
        assert!(times[1] < 20_000, "waktu berulang dari nol");
    }

    #[test]
    fn unknown_segments_are_refused() {
        assert!(wrap(b"").is_none());
        assert!(wrap(&adts(50, 1)).is_none(), "tanpa tanda waktu");
        assert!(wrap(&id3(5)).is_none(), "tanpa suara");
        assert!(wrap(b"ID3\x04\x00\x00\x00\x00\x7F\x7F").is_none(), "tanda terpotong");
    }

    /// Pembanding dari ISO 13818-1: PAT buatan ffmpeg dengan isi yang sama
    /// berakhir dengan CRC 2A B1 04 B2 (program 1 di PID 0x1000).
    #[test]
    fn table_checksum() {
        let table = [0x00, 0xB0, 0x0D, 0x00, 0x01, 0xC1, 0x00, 0x00, 0x00, 0x01, 0xF0, 0x00];
        assert_eq!(pat(), table);
        assert_eq!(crc32(&table), 0x2AB1_04B2);
    }
}
