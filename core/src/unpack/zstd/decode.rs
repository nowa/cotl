//! The decoder: frames, blocks, literals and sequences, as RFC 8878 section 3 describes,
//! with every rule of the format checked.

use super::WINDOW_MAX;
use super::bits::Backward;
use super::fse::{self, Distribution, State};
use super::huffman::Huffman;
use super::xxhash::xxh64;
use crate::unpack::{Error, Meter};

const MAGIC: u32 = 0xFD2F_B528;
/// The magic numbers of skippable frames, 0x184D2A50 to 0x184D2A5F.
const SKIPPABLE: u32 = 0x184D_2A50;
const BLOCK_MAX: usize = 128 << 10;

/// Reads every frame of `input`, one behind another, and passes skippable ones over.
pub(in crate::unpack) fn frames(input: &[u8], meter: &mut Meter<'_>) -> Result<Vec<u8>, Error> {
    let mut output = Vec::new();
    Decoder::new().frames(input, meter, &mut output)?;
    Ok(output)
}

/// A decoder, which keeps its tables and a buffer for the literals of a block between frames.
#[derive(Debug)]
struct Decoder {
    tables: Box<Tables>,
    /// A block's literals, when they are coded or repeated; at most 128 KB.
    literals: Vec<u8>,
}

/// What a frame's blocks carry from one to the next.
#[derive(Debug)]
struct Tables {
    huffman: Huffman,
    has_huffman: bool,
    literal_lengths: Sequences,
    offsets: Sequences,
    match_lengths: Sequences,
    /// Whether a block had sequences, whose tables a later one can repeat.
    has_sequences: bool,
    repeats: [usize; 3],
    scratch: [State; 1 << fse::LOG_MAX],
}

/// The decoding table of one kind of code in the sequences.
#[derive(Clone, Debug)]
struct Sequences {
    states: [Code; 1 << fse::LOG_MAX],
    log: u32,
}

/// A state of a sequences table, with its code's value: `base` plus `extra` bits; and
/// the next state: `next` plus `bits` bits.
#[derive(Clone, Copy, Debug, Default)]
struct Code {
    base: u32,
    extra: u8,
    bits: u8,
    next: u16,
}

/// A frame's facts that its blocks are checked against.
#[derive(Clone, Copy, Debug)]
struct Frame {
    /// Where the frame's output starts.
    start: usize,
    window: usize,
    block_max: usize,
    /// Where the output must end: the content size, if the header gives it.
    end: Option<usize>,
    /// Where the caller's limit ends.
    limit: usize,
}

impl Decoder {
    fn new() -> Self {
        let sequences = Sequences {
            states: [Code::default(); 1 << fse::LOG_MAX],
            log: 0,
        };
        Self {
            tables: Box::new(Tables {
                huffman: Huffman::new(),
                has_huffman: false,
                literal_lengths: sequences.clone(),
                offsets: sequences.clone(),
                match_lengths: sequences,
                has_sequences: false,
                repeats: [1, 4, 8],
                scratch: [State::default(); 1 << fse::LOG_MAX],
            }),
            literals: Vec::new(),
        }
    }

    fn frames(
        &mut self,
        data: &[u8],
        meter: &mut Meter<'_>,
        output: &mut Vec<u8>,
    ) -> Result<(), Error> {
        let mut input = data;
        loop {
            let Some((magic, rest)) = input.split_first_chunk::<4>() else {
                return Err(Error::Truncated);
            };
            let magic = u32::from_le_bytes(*magic);
            input = if magic == MAGIC {
                self.frame(rest, meter, output)?
            } else if magic & !0xF == SKIPPABLE {
                let Some((size, rest)) = rest.split_first_chunk::<4>() else {
                    return Err(Error::Truncated);
                };
                let size = u32::from_le_bytes(*size) as usize;
                rest.get(size..).ok_or(Error::Truncated)?
            } else if input.len() == data.len() {
                return Err(Error::NotOne);
            } else {
                return Err(Error::Behind);
            };
            if input.is_empty() {
                return Ok(());
            }
        }
    }

    /// Reads one frame after its magic number; returns the input after it.
    fn frame<'a>(
        &mut self,
        input: &'a [u8],
        meter: &mut Meter<'_>,
        output: &mut Vec<u8>,
    ) -> Result<&'a [u8], Error> {
        let mut reader = Reader(input);
        let descriptor = reader.byte()?;
        if descriptor & 0x08 != 0 {
            return Err(Error::Malformed("a frame header's reserved bit is set"));
        }
        let single = descriptor & 0x20 != 0;
        let checksum = descriptor & 0x04 != 0;
        let window = if single {
            None
        } else {
            let byte = reader.byte()?;
            let base = 1u64 << (10 + (byte >> 3));
            Some(base + (base >> 3) * u64::from(byte & 7))
        };
        let dictionary = reader.number([0, 1, 2, 4][usize::from(descriptor & 3)])?;
        if dictionary != 0 {
            return Err(Error::Dictionary);
        }
        let content = match descriptor >> 6 {
            0 if single => Some(reader.number(1)?),
            0 => None,
            1 => Some(reader.number(2)? + 256),
            2 => Some(reader.number(4)?),
            _ => Some(reader.number(8)?),
        };
        let window = match (window, content) {
            (Some(window), _) | (None, Some(window)) => window,
            (None, None) => unreachable!("a single segment has a content size"),
        };
        if window > WINDOW_MAX {
            return Err(Error::Window);
        }
        let (start, limit) = (output.len(), meter.most);
        let window = window as usize;
        let frame = Frame {
            start,
            window,
            block_max: window.min(BLOCK_MAX),
            // A size past the limit is no failure by itself: the frame may hold less.
            end: content.map(|content| {
                let content = usize::try_from(content).unwrap_or(usize::MAX);
                start.saturating_add(content)
            }),
            limit,
        };
        // Room for the content the header declares, up to a block: what a frame holds
        // past that is reserved as its blocks give it, so that a few bytes that declare
        // a large content cannot make the decoder allocate it.
        if let Some(end) = frame.end {
            output.reserve((end - start).min(BLOCK_MAX));
        }
        let tables = &mut self.tables;
        tables.has_huffman = false;
        tables.has_sequences = false;
        tables.repeats = [1, 4, 8];

        loop {
            meter.begins_a_block()?;
            let header = reader.number(3)? as usize;
            let size = header >> 3;
            if size > frame.block_max {
                return Err(Error::Malformed("a block is larger than its frame allows"));
            }
            match header >> 1 & 3 {
                0 => {
                    let data = reader.take(size)?;
                    frame.room(output.len(), size)?;
                    output.extend_from_slice(data);
                }
                1 => {
                    let byte = reader.byte()?;
                    frame.room(output.len(), size)?;
                    output.resize(output.len() + size, byte);
                }
                2 => {
                    let data = reader.take(size)?;
                    self.block(data, &frame, output)?;
                }
                _ => return Err(Error::Malformed("a block's type is reserved")),
            }
            meter.has_written(output.len())?;
            if header & 1 == 1 {
                break;
            }
        }

        if checksum {
            let expected = reader.number(4)?;
            if xxh64(&output[start..], 0) as u32 != expected as u32 {
                return Err(Error::Checksum);
            }
        }
        if frame.end.is_some_and(|end| end != output.len()) {
            return Err(Error::Malformed(
                "a frame's content is not the size its header gives",
            ));
        }
        Ok(reader.0)
    }

    /// Reads a compressed block: its literals, then its sequences, which it carries out.
    fn block(&mut self, data: &[u8], frame: &Frame, output: &mut Vec<u8>) -> Result<(), Error> {
        let (literals, used) = self.literals(data, frame.block_max)?;
        let tables = &mut *self.tables;
        // The literals, and bytes after them that copies of 16 bytes may read past their
        // end: the rest of the block, or the buffer's spare room.
        let (literals, length): (&[u8], usize) = match literals {
            Literals::Raw(from, to) => (&data[from..], to - from),
            Literals::Buffered(length) => (&self.literals, length),
        };
        let data = &data[used..];

        // The space the block may fill: its largest size, within the frame's content
        // size and the caller's limit.
        let pos = output.len();
        let mut end = pos + frame.block_max;
        if let Some(frame_end) = frame.end {
            end = end.min(frame_end);
        }
        let limited = frame.limit < end;
        end = end.min(frame.limit);
        let overflow = if limited {
            Error::Most
        } else {
            Error::Malformed("a block's output passes its size")
        };

        let Some((count, data)) = sequence_count(data)? else {
            if pos + length > end {
                return Err(overflow);
            }
            output.extend_from_slice(&literals[..length]);
            return Ok(());
        };
        let Some((&modes, mut data)) = data.split_first() else {
            return Err(Error::Malformed("a block's sequences pass its end"));
        };
        if modes & 3 != 0 {
            return Err(Error::Malformed("the sequences' reserved bits are set"));
        }
        if count > frame.block_max / 3 + 1 {
            return Err(Error::Malformed(
                "a block has more sequences than it can hold",
            ));
        }
        for (kind, mode) in [
            (Kind::LiteralLengths, modes >> 6),
            (Kind::Offsets, modes >> 4 & 3),
            (Kind::MatchLengths, modes >> 2 & 3),
        ] {
            let table = match kind {
                Kind::LiteralLengths => &mut tables.literal_lengths,
                Kind::Offsets => &mut tables.offsets,
                Kind::MatchLengths => &mut tables.match_lengths,
            };
            let used = table.read(kind, mode, data, tables.has_sequences, &mut tables.scratch)?;
            data = &data[used..];
        }
        tables.has_sequences = true;

        let mut bits = Backward::new(data)?;
        let mut run = Run {
            states: [
                bits.read(tables.literal_lengths.log) as usize,
                bits.read(tables.offsets.log) as usize,
                bits.read(tables.match_lengths.log) as usize,
            ],
            bits,
            repeats: tables.repeats,
            used: 0,
            pos,
            left: count,
            pending: None,
        };
        run.bits.reload();

        // Room for ROOM times what the block makes at least, its literals and 3 bytes
        // for each sequence, up to its end. A block that makes more goes on where it
        // stopped in twice the room, so that a frame of many small blocks does not clear
        // 128 KB for each, and the loop works in a slice.
        let mut room = (pos + ROOM * (length + 3 * count) + WILD).min(end);
        let result = loop {
            output.resize(room, 0);
            match execute(
                literals, length, tables, &mut run, output, end, frame, overflow,
            ) {
                Ok(Executed::Short(needed)) => {
                    room = (needed + WILD).max(pos + 2 * (room - pos)).min(end);
                }
                Ok(Executed::Done(written)) => {
                    tables.repeats = run.repeats;
                    break Ok(written);
                }
                Err(error) => break Err(error),
            }
        };
        match result {
            Ok(written) => {
                output.truncate(written);
                Ok(())
            }
            Err(error) => {
                output.truncate(pos);
                Err(error)
            }
        }
    }

    /// Reads the literals section at the start of a block. Returns where the literals
    /// are, and the bytes the section took.
    fn literals(&mut self, data: &[u8], block_max: usize) -> Result<(Literals, usize), Error> {
        let Some(&first) = data.first() else {
            return Err(Error::Malformed("a block has no literals section"));
        };
        let byte = |index: usize| {
            data.get(index)
                .map(|&byte| byte as usize)
                .ok_or(Error::Malformed("a literals header passes its block's end"))
        };
        let first = usize::from(first);
        let kind = first & 3;
        let format = first >> 2 & 3;
        if kind < 2 {
            let (length, header) = match format {
                0 | 2 => (first >> 3, 1),
                1 => ((first >> 4) + (byte(1)? << 4), 2),
                _ => ((first >> 4) + (byte(1)? << 4) + (byte(2)? << 12), 3),
            };
            if length > block_max {
                return Err(Error::Malformed("a block's literals are larger than it"));
            }
            if kind == 0 {
                if header + length > data.len() {
                    return Err(Error::Malformed("raw literals pass their block's end"));
                }
                return Ok((Literals::Raw(header, header + length), header + length));
            }
            let byte = byte(header)? as u8;
            self.buffer(length).fill(byte);
            return Ok((Literals::Buffered(length), header + 1));
        }

        let (length, size, header) = match format {
            0 | 1 => {
                let value = first | byte(1)? << 8 | byte(2)? << 16;
                (value >> 4 & 0x3FF, value >> 14, 3)
            }
            2 => {
                let value = first | byte(1)? << 8 | byte(2)? << 16 | byte(3)? << 24;
                (value >> 4 & 0x3FFF, value >> 18, 4)
            }
            _ => {
                // The size ends past the 32 bits that a `usize` may have.
                let value = first | byte(1)? << 8 | byte(2)? << 16 | (byte(3)? & 0x3F) << 24;
                let size = byte(3)? >> 6 | byte(4)? << 2;
                (value >> 4 & 0x3FFFF, value >> 22 | size << 8, 5)
            }
        };
        if length > block_max {
            return Err(Error::Malformed("a block's literals are larger than it"));
        }
        let Some(mut coded) = data.get(header..header + size) else {
            return Err(Error::Malformed("coded literals pass their block's end"));
        };
        let tables = &mut *self.tables;
        if kind == 2 {
            let used = tables.huffman.read(coded)?;
            tables.has_huffman = true;
            coded = &coded[used..];
        } else if !tables.has_huffman {
            return Err(Error::Malformed(
                "literals repeat a Huffman code before any",
            ));
        }
        let out = buffer(&mut self.literals, length);
        if format == 0 {
            tables.huffman.decode(coded, out)?;
        } else {
            tables.huffman.decode_four(coded, out)?;
        }
        Ok((Literals::Buffered(length), header + size))
    }

    fn buffer(&mut self, length: usize) -> &mut [u8] {
        buffer(&mut self.literals, length)
    }
}

/// Where a block's literals are.
#[derive(Clone, Copy, Debug)]
enum Literals {
    /// In the block, between two places of its data.
    Raw(usize, usize),
    /// In the decoder's buffer, from its start.
    Buffered(usize),
}

/// The first `length` bytes of the buffer of literals, which keeps [`WILD`] bytes of
/// room after them.
fn buffer(literals: &mut Vec<u8>, length: usize) -> &mut [u8] {
    if literals.len() < length + WILD {
        // What it held is let go first, and the room is no more than asked for.
        *literals = Vec::new();
        literals.reserve_exact(length + WILD);
        literals.resize(length + WILD, 0);
    }
    &mut literals[..length]
}

/// Reads the number of sequences; `None` when there are none, which must end the block.
fn sequence_count(data: &[u8]) -> Result<Option<(usize, &[u8])>, Error> {
    let byte = |index: usize| {
        data.get(index)
            .map(|&byte| usize::from(byte))
            .ok_or(Error::Malformed("a block's sequences pass its end"))
    };
    let first = byte(0)?;
    let (count, header) = match first {
        0..128 => (first, 1),
        128..255 => ((first - 128) << 8 | byte(1)?, 2),
        _ => (byte(1)? | byte(2)? << 8 | 0x7F00, 3),
    };
    if count == 0 {
        if data.len() != header {
            return Err(Error::Malformed("a block has bytes after no sequences"));
        }
        return Ok(None);
    }
    Ok(Some((count, &data[header..])))
}

/// The three kinds of code in the sequences.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    LiteralLengths,
    Offsets,
    MatchLengths,
}

#[rustfmt::skip]
pub(crate) const LITERAL_LENGTHS: [(u32, u8); 36] = [
    (0, 0), (1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 0), (7, 0),
    (8, 0), (9, 0), (10, 0), (11, 0), (12, 0), (13, 0), (14, 0), (15, 0),
    (16, 1), (18, 1), (20, 1), (22, 1), (24, 2), (28, 2), (32, 3), (40, 3),
    (48, 4), (64, 6), (128, 7), (256, 8), (512, 9), (1024, 10), (2048, 11), (4096, 12),
    (8192, 13), (16384, 14), (32768, 15), (65536, 16),
];

#[rustfmt::skip]
pub(crate) const MATCH_LENGTHS: [(u32, u8); 53] = [
    (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0),
    (11, 0), (12, 0), (13, 0), (14, 0), (15, 0), (16, 0), (17, 0), (18, 0),
    (19, 0), (20, 0), (21, 0), (22, 0), (23, 0), (24, 0), (25, 0), (26, 0),
    (27, 0), (28, 0), (29, 0), (30, 0), (31, 0), (32, 0), (33, 0), (34, 0),
    (35, 1), (37, 1), (39, 1), (41, 1), (43, 2), (47, 2), (51, 3), (59, 3),
    (67, 4), (83, 4), (99, 5), (131, 7), (259, 8), (515, 9), (1027, 10), (2051, 11),
    (4099, 12), (8195, 13), (16387, 14), (32771, 15), (65539, 16),
];

impl Kind {
    /// The largest code, and the largest accuracy of a table.
    pub(crate) fn limits(self) -> (usize, u32) {
        match self {
            Self::LiteralLengths => (35, 9),
            Self::Offsets => (31, 8),
            Self::MatchLengths => (52, 9),
        }
    }

    /// A code's value: its base, and the extra bits added to it. An offset's value is
    /// that of RFC 8878: 1 to 3 name a repeat offset, and others are the offset plus 3.
    fn value(self, code: u8) -> (u32, u8) {
        match self {
            Self::LiteralLengths => LITERAL_LENGTHS[usize::from(code)],
            Self::Offsets => (1 << code, code),
            Self::MatchLengths => MATCH_LENGTHS[usize::from(code)],
        }
    }

    /// The predefined distribution of section 3.1.1.3.2.2.
    pub(crate) fn predefined(self) -> Distribution {
        match self {
            Self::LiteralLengths => Distribution::of(
                &[
                    4, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3,
                    2, 1, 1, 1, 1, 1, -1, -1, -1, -1,
                ],
                6,
            ),
            Self::MatchLengths => Distribution::of(
                &[
                    1, 4, 3, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
                    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1,
                    -1, -1,
                ],
                6,
            ),
            Self::Offsets => Distribution::of(
                &[
                    1, 1, 1, 1, 1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1,
                    -1, -1, -1,
                ],
                5,
            ),
        }
    }
}

impl Sequences {
    /// Makes the table a block's mode asks for, reading its description from the start
    /// of `data` if it has one. Returns the bytes it took.
    fn read(
        &mut self,
        kind: Kind,
        mode: u8,
        data: &[u8],
        has_sequences: bool,
        scratch: &mut [State; 1 << fse::LOG_MAX],
    ) -> Result<usize, Error> {
        let (symbol_max, log_max) = kind.limits();
        let (distribution, used) = match mode {
            0 => (kind.predefined(), 0),
            1 => {
                let Some(&code) = data.first() else {
                    return Err(Error::Malformed("a block's sequences pass its end"));
                };
                if usize::from(code) > symbol_max {
                    return Err(Error::Malformed("a sequences code is out of range"));
                }
                let (base, extra) = kind.value(code);
                self.states[0] = Code {
                    base,
                    extra,
                    bits: 0,
                    next: 0,
                };
                self.log = 0;
                return Ok(1);
            }
            2 => Distribution::read(data, log_max, symbol_max)?,
            _ => {
                if !has_sequences {
                    return Err(Error::Malformed("sequences repeat a table before any"));
                }
                return Ok(0);
            }
        };
        fse::build(&distribution, scratch)?;
        let size = 1 << distribution.log;
        for (code, state) in self.states[..size].iter_mut().zip(&scratch[..size]) {
            let (base, extra) = kind.value(state.symbol);
            *code = Code {
                base,
                extra,
                bits: state.bits,
                next: state.base,
            };
        }
        self.log = distribution.log;
        Ok(used)
    }
}

/// How many bytes a short copy moves at once. A copy of fewer bytes writes past its end
/// when there is room, since what follows is written over later.
const WILD: usize = 16;

/// The length from which a match apart from what it writes is moved in one copy: the
/// library's copy moves a long run faster than chunks of 16 do, as whole screens drawn
/// again make them, and a shorter one costs more as a call than as chunks.
const LONG: usize = 64;

/// A sequence as decoded: literals to copy, then a match of `length` bytes from
/// `offset` back.
#[derive(Clone, Copy, Debug, Default)]
struct Sequence {
    literals: u32,
    length: u32,
    offset: u32,
}

/// How many times what a block makes at least the room for its output starts at.
const ROOM: usize = 8;

/// Where carrying out a block's sequences has reached, kept when the room ends so that
/// the block goes on from there with more.
#[derive(Clone, Copy, Debug)]
struct Run<'a> {
    bits: Backward<'a>,
    states: [usize; 3],
    repeats: [usize; 3],
    /// The literals copied so far.
    used: usize,
    /// Where the output has reached.
    pos: usize,
    /// The sequences not yet decoded.
    left: usize,
    /// A sequence decoded but not carried out, for want of room.
    pending: Option<Sequence>,
}

/// What carrying out a block's sequences came to.
enum Executed {
    /// Where the block's output ends.
    Done(usize),
    /// The room ended before this end, within the block's: the block goes on with more.
    /// Nothing before the run's place or outside the room was changed.
    Short(usize),
}

/// Decodes a block's sequences and carries them out into `out`, from where `run` has
/// reached, then copies the literals left: of the first `length` bytes of `literals`.
/// The block may end at `limit`; when `out` ends before it and a sequence needs more,
/// keeps the place in `run` and says so. The repeat offsets are left in `run`.
// Kept out of line, so that its loop has the registers to itself: 4% faster.
#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn execute(
    literals: &[u8],
    length: usize,
    tables: &Tables,
    run: &mut Run<'_>,
    out: &mut [u8],
    limit: usize,
    frame: &Frame,
    overflow: Error,
) -> Result<Executed, Error> {
    let short = |needed: usize, room: usize| {
        if room < limit {
            Ok(Executed::Short(needed))
        } else {
            Err(overflow)
        }
    };
    let Run {
        mut bits,
        mut states,
        mut repeats,
        mut used,
        mut pos,
        left,
        pending,
    } = *run;
    if let Some(sequence) = pending {
        let end = pos + sequence.literals as usize + sequence.length as usize;
        if end > out.len() {
            return short(end, out.len());
        }
        carry_out_pending(out, literals, used, pos, sequence, frame)?;
        used += sequence.literals as usize;
        pos = end;
    }
    for left in (0..left).rev() {
        // The last sequence of the block has no next states to read.
        let sequence = decode_sequence(&mut bits, tables, &mut states, &mut repeats, left > 0)?;
        let literal_length = sequence.literals as usize;
        if literal_length > length - used {
            return Err(Error::Malformed(
                "sequences take more literals than there are",
            ));
        }
        let end = pos + literal_length + sequence.length as usize;
        if end > out.len() {
            let pending = Some(sequence);
            *run = Run {
                bits,
                states,
                repeats,
                used,
                pos,
                left,
                pending,
            };
            return short(end, out.len());
        }
        carry_out(out, literals, used, pos, sequence, frame)?;
        used += literal_length;
        pos = end;
    }
    if !bits.finished() {
        return Err(Error::Malformed(
            "a block's sequences are not read to their end",
        ));
    }
    let rest = &literals[used..length];
    if pos + rest.len() > out.len() {
        let (left, pending) = (0, None);
        *run = Run {
            bits,
            states,
            repeats,
            used,
            pos,
            left,
            pending,
        };
        return short(pos + rest.len(), out.len());
    }
    out[pos..pos + rest.len()].copy_from_slice(rest);
    run.repeats = repeats;
    Ok(Executed::Done(pos + rest.len()))
}

/// As [`carry_out`], out of line: for the sequence a block stopped at, so that the loop
/// of `execute` keeps its registers, as a second copy of it inlined there does not:
/// 2.8% fewer instructions.
#[cold]
#[inline(never)]
fn carry_out_pending(
    out: &mut [u8],
    literals: &[u8],
    used: usize,
    pos: usize,
    sequence: Sequence,
    frame: &Frame,
) -> Result<(), Error> {
    carry_out(out, literals, used, pos, sequence, frame)
}

/// Carries out a sequence whose output fits in `out`: copies its literals from `used`
/// to `pos`, then its match.
#[inline(always)]
fn carry_out(
    out: &mut [u8],
    literals: &[u8],
    used: usize,
    pos: usize,
    sequence: Sequence,
    frame: &Frame,
) -> Result<(), Error> {
    let literal_length = sequence.literals as usize;
    let match_length = sequence.length as usize;
    let offset = sequence.offset as usize;
    if literal_length <= WILD && used + WILD <= literals.len() && pos + WILD <= out.len() {
        copy_16(out, pos, &literals[used..]);
    } else {
        out[pos..pos + literal_length].copy_from_slice(&literals[used..used + literal_length]);
    }
    let pos = pos + literal_length;
    if offset > pos - frame.start || offset > frame.window {
        return Err(Error::Malformed(
            "an offset reaches past the frame's window",
        ));
    }
    if pos + match_length + WILD <= out.len() {
        copy_match_wild(out, pos, offset, match_length);
    } else {
        copy_match(out, pos, offset, match_length);
    }
    Ok(())
}

/// Decodes one sequence from the states of the three tables, and reads their next
/// states if `next`.
#[inline(always)]
fn decode_sequence(
    bits: &mut Backward<'_>,
    tables: &Tables,
    states: &mut [usize; 3],
    repeats: &mut [usize; 3],
    next: bool,
) -> Result<Sequence, Error> {
    const MASK: usize = (1 << fse::LOG_MAX) - 1;
    let length_code = tables.literal_lengths.states[states[0] & MASK];
    let offset_code = tables.offsets.states[states[1] & MASK];
    let match_code = tables.match_lengths.states[states[2] & MASK];

    let value = offset_code.base as usize + bits.read(u32::from(offset_code.extra)) as usize;
    let match_length = match_code.base + bits.read(u32::from(match_code.extra)) as u32;
    if offset_code.extra + match_code.extra + length_code.extra >= 31 {
        bits.reload();
    }
    let literal_length = length_code.base + bits.read(u32::from(length_code.extra)) as u32;
    if next {
        states[0] = usize::from(length_code.next) + bits.read(u32::from(length_code.bits)) as usize;
        states[2] = usize::from(match_code.next) + bits.read(u32::from(match_code.bits)) as usize;
        states[1] = usize::from(offset_code.next) + bits.read(u32::from(offset_code.bits)) as usize;
        bits.reload();
    }

    let offset = if value > 3 {
        let offset = value - 3;
        *repeats = [offset, repeats[0], repeats[1]];
        offset
    } else {
        // With no literals before it, a repeat names the next one, and 3 the most recent
        // less one.
        let index = value - 1 + usize::from(literal_length == 0);
        let offset = match index {
            0 => repeats[0],
            3 => repeats[0] - 1,
            _ => repeats[index],
        };
        if offset == 0 {
            return Err(Error::Malformed("a repeat offset is 0"));
        }
        match index {
            0 => {}
            1 => *repeats = [offset, repeats[0], repeats[2]],
            _ => *repeats = [offset, repeats[0], repeats[1]],
        }
        offset
    };
    Ok(Sequence {
        literals: literal_length,
        length: match_length,
        offset: offset as u32,
    })
}

/// Copies the first 16 bytes of `from` to `out` at `to`.
#[inline(always)]
fn copy_16(out: &mut [u8], to: usize, from: &[u8]) {
    let mut chunk = [0; WILD];
    chunk.copy_from_slice(&from[..WILD]);
    out[to..to + WILD].copy_from_slice(&chunk);
}

/// As [`copy_match`], in copies of 16 bytes, which may write up to 15 bytes past the
/// match: `out` must have that room.
#[inline(always)]
fn copy_match_wild(out: &mut [u8], pos: usize, offset: usize, length: usize) {
    let from = pos - offset;
    if offset >= WILD {
        if length >= LONG && offset >= length {
            out.copy_within(from..from + length, pos);
            return;
        }
        // Each copy reads bytes at least 16 before those it writes, so all are final.
        let mut done = 0;
        while done < length {
            let mut chunk = [0; WILD];
            chunk.copy_from_slice(&out[from + done..from + done + WILD]);
            out[pos + done..pos + done + WILD].copy_from_slice(&chunk);
            done += WILD;
        }
        return;
    }
    // A nearer match repeats its first `offset` bytes: spread them over 16, and write
    // those as often as needed, each time as far on as whole repeats reach.
    let mut near = [0; WILD];
    near.copy_from_slice(&out[from..from + WILD]);
    let mut pattern = [0; WILD];
    for index in 0..WILD {
        pattern[index] = if index < offset {
            near[index]
        } else {
            pattern[index - offset]
        };
    }
    let step = WILD - WILD % offset;
    let mut done = 0;
    while done < length {
        out[pos + done..pos + done + WILD].copy_from_slice(&pattern);
        done += step;
    }
}

/// Copies `length` bytes from `offset` back to `pos`, as LZ77 does: a match nearer than
/// its length repeats the bytes it has copied.
fn copy_match(out: &mut [u8], pos: usize, offset: usize, length: usize) {
    let from = pos - offset;
    if offset >= length {
        out.copy_within(from..from + length, pos);
        return;
    }
    // The bytes from `from` repeat every `offset`: copy them, then twice as many, and
    // so on, each copy from a part already written.
    let mut done = 0;
    while done < length {
        let count = (offset + done).min(length - done);
        out.copy_within(from..from + count, pos + done);
        done += count;
    }
}

impl Frame {
    /// Checks that `size` more bytes fit after `pos`.
    fn room(&self, pos: usize, size: usize) -> Result<(), Error> {
        if pos + size > self.limit {
            return Err(Error::Most);
        }
        if self.end.is_some_and(|end| pos + size > end) {
            return Err(Error::Malformed(
                "a frame's content is not the size its header gives",
            ));
        }
        Ok(())
    }
}

/// Reads the fields of a frame from the front.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], Error> {
        if count > self.0.len() {
            return Err(Error::Truncated);
        }
        let (taken, rest) = self.0.split_at(count);
        self.0 = rest;
        Ok(taken)
    }

    fn byte(&mut self) -> Result<u8, Error> {
        Ok(self.take(1)?[0])
    }

    /// A little-endian number of `size` bytes, at most 8.
    fn number(&mut self, size: usize) -> Result<u64, Error> {
        let mut bytes = [0; 8];
        bytes[..size].copy_from_slice(self.take(size)?);
        Ok(u64::from_le_bytes(bytes))
    }
}
