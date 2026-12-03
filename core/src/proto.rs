pub const VENDOR: u16 = 0x320f;
pub const PRODUCT: u16 = 0x505b;
pub const REPORT_ID: u8 = 0x04;
pub const KEY_EVENT_ID: u8 = 0x03;
pub const PACKET: usize = 64;
pub const CHUNK: usize = 56;
const COMMAND: usize = 3;
const LENGTH: usize = 4;
const OFFSET: usize = 5;
const STATUS: usize = 7;
const DATA: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Read {
    Begin = 0x01,
    End = 0x02,
    Info = 0x03,
    Config = 0x05,
    KeyTable = 0x07,
    LedTable = 0x1b,
}

fn packet(command: u8, length: u8, offset: u16) -> [u8; PACKET] {
    let mut out = [0u8; PACKET];
    out[0] = REPORT_ID;
    out[COMMAND] = command;
    out[LENGTH] = length;
    out[OFFSET..OFFSET + 2].copy_from_slice(&offset.to_le_bytes());
    let sum = checksum(&out);
    out[1..3].copy_from_slice(&sum.to_le_bytes());
    out
}

pub fn checksum(packet: &[u8; PACKET]) -> u16 {
    packet[COMMAND..].iter().fold(0u16, |sum, &byte| sum.wrapping_add(u16::from(byte)))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Write {
    Keymap = 0x09,
    Macros = 0x15,
}

pub fn write_request(command: Write, offset: u16, data: &[u8]) -> [u8; PACKET] {
    let length = data.len().min(CHUNK);
    let mut out = packet(command as u8, length as u8, offset);
    out[DATA..DATA + length].copy_from_slice(&data[..length]);
    let sum = checksum(&out);
    out[1..3].copy_from_slice(&sum.to_le_bytes());
    out
}

pub const STREAM: u8 = 0x12;
pub const LEDS: usize = 128;
pub const FRAME: usize = LEDS * 3;

pub fn stream_request(offset: u16, colors: &[u8]) -> [u8; PACKET] {
    let length = colors.len().min(CHUNK);
    let mut out = packet(STREAM, length as u8, offset);
    out[DATA..DATA + length].copy_from_slice(&colors[..length]);
    let sum = checksum(&out);
    out[1..3].copy_from_slice(&sum.to_le_bytes());
    out
}

pub fn stream_frame(frame: &[u8; FRAME]) -> impl Iterator<Item = [u8; PACKET]> + '_ {
    chunks(FRAME).map(move |(offset, length)| stream_request(offset, &frame[usize::from(offset)..usize::from(offset) + usize::from(length)]))
}

pub fn read_request(command: Read, length: u8, offset: u16) -> [u8; PACKET] {
    let length = if matches!(command, Read::Begin | Read::End) { 0 } else { length.min(CHUNK as u8) };
    packet(command as u8, length, offset)
}

pub fn chunks(total: usize) -> impl Iterator<Item = (u16, u8)> {
    (0..total).step_by(CHUNK).map(move |start| (start as u16, (total - start).min(CHUNK) as u8))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reply<'a> {
    pub command: u8,
    pub status: u8,
    pub data: &'a [u8],
}

impl Reply<'_> {
    pub fn failed(&self) -> bool {
        self.status == 0xff || self.status == 0xfe
    }
}

pub fn reply(bytes: &[u8]) -> Option<Reply<'_>> {
    if bytes.len() < DATA || bytes[0] != REPORT_ID {
        return None;
    }
    Some(Reply { command: bytes[COMMAND], status: bytes[STATUS], data: &bytes[DATA..] })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyEvent {
    Down(u8),
    Up(u8),
}

pub fn key_event(bytes: &[u8]) -> Option<KeyEvent> {
    match bytes {
        [KEY_EVENT_ID, slot, 0x05, ..] => Some(KeyEvent::Down(*slot)),
        [KEY_EVENT_ID, slot, 0x06, ..] => Some(KeyEvent::Up(*slot)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn begin_matches_the_vendor_bytes() {
        let begin = read_request(Read::Begin, 9, 0);
        assert_eq!(&begin[..8], &[0x04, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00]);
        assert!(begin[8..].iter().all(|&byte| byte == 0));
    }

    #[test]
    fn reads_carry_length_offset_and_a_checksum_over_bytes_three_on() {
        let read = read_request(Read::Config, 26, 0x0019);
        assert_eq!(&read[..8], &[0x04, 0x38, 0x00, 0x05, 0x1a, 0x19, 0x00, 0x00]);
        assert_eq!(checksum(&read), 0x05 + 0x1a + 0x19);
        assert_eq!(read_request(Read::KeyTable, 200, 0)[4], 56);
    }

    #[test]
    fn long_reads_are_cut_into_56_byte_pieces() {
        let pieces: heapless_like::Pieces = chunks(130).collect();
        assert_eq!(pieces.as_slice(), &[(0, 56), (56, 56), (112, 18)]);
        assert_eq!(chunks(0).count(), 0);
    }

    #[test]
    fn replies_and_key_events_are_told_apart() {
        let mut answer = [0u8; PACKET];
        answer[0] = 4;
        answer[3] = 0x03;
        answer[8] = 0xaa;
        let parsed = reply(&answer).unwrap();
        assert_eq!((parsed.command, parsed.status, parsed.data[0], parsed.failed()), (0x03, 0, 0xaa, false));
        answer[7] = 0xff;
        assert!(reply(&answer).unwrap().failed());
        assert_eq!(reply(&[3, 0x11, 5]), None);
        assert_eq!(key_event(&[3, 0x11, 5]), Some(KeyEvent::Down(0x11)));
        assert_eq!(key_event(&[3, 0x11, 6, 0]), Some(KeyEvent::Up(0x11)));
        assert_eq!(key_event(&[1, 0, 0]), None);
    }

    #[test]
    fn a_live_frame_goes_out_as_seven_stream_packets_with_their_own_checksums() {
        let mut frame = [0u8; FRAME];
        frame[0] = 0xff;
        frame[FRAME - 1] = 0x10;
        let packets: heapless_like::Packets = stream_frame(&frame).collect();
        let packets = packets.as_slice();
        assert_eq!(packets.len(), 7);
        assert_eq!(&packets[0][..9], &[0x04, 0x49, 0x01, 0x12, 56, 0, 0, 0, 0xff]);
        assert_eq!(&packets[6][3..7], &[0x12, 48, 0x50, 0x01]);
        assert_eq!(packets[6][8 + 47], 0x10);
        for packet in packets {
            assert_eq!(u16::from_le_bytes([packet[1], packet[2]]), checksum(packet));
        }
    }

    mod heapless_like {
        pub struct Packets([[u8; super::PACKET]; 8], usize);

        impl Packets {
            pub fn as_slice(&self) -> &[[u8; super::PACKET]] {
                &self.0[..self.1]
            }
        }

        impl FromIterator<[u8; super::PACKET]> for Packets {
            fn from_iter<I: IntoIterator<Item = [u8; super::PACKET]>>(iter: I) -> Self {
                let mut out = Packets([[0; super::PACKET]; 8], 0);
                for item in iter {
                    out.0[out.1] = item;
                    out.1 += 1;
                }
                out
            }
        }

        pub struct Pieces([(u16, u8); 8], usize);

        impl Pieces {
            pub fn as_slice(&self) -> &[(u16, u8)] {
                &self.0[..self.1]
            }
        }

        impl FromIterator<(u16, u8)> for Pieces {
            fn from_iter<I: IntoIterator<Item = (u16, u8)>>(iter: I) -> Self {
                let mut out = Pieces([(0, 0); 8], 0);
                for item in iter {
                    out.0[out.1] = item;
                    out.1 += 1;
                }
                out
            }
        }
    }
}
