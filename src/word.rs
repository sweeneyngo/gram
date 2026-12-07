use std::fmt;

pub const MAX_LEN: usize = 25;
const BITS: usize = 5;
const FIELD: u128 = 31;

/// A lowercase word packed 5 bits per letter (a=1..z=26), letter `i` at bits `5i..5i+5`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct Code(pub u128);

fn mask(letters: usize) -> u128 {
    (1u128 << (BITS * letters)) - 1
}

impl Code {
    pub fn encode(word: &str) -> Option<Code> {
        if word.is_empty() || word.len() > MAX_LEN {
            return None;
        }
        word.bytes().enumerate().try_fold(Code(0), |acc, (i, b)| {
            b.is_ascii_lowercase()
                .then(|| Code(acc.0 | (u128::from(b - b'a' + 1) << (BITS * i))))
        })
    }

    pub fn len(self) -> usize {
        match self.0 {
            0 => 0,
            c => (127 - c.leading_zeros() as usize) / BITS + 1,
        }
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn letter(self, i: usize) -> u8 {
        ((self.0 >> (BITS * i)) & FIELD) as u8
    }

    pub fn letters(self) -> impl Iterator<Item = u8> {
        (0..self.len()).map(move |i| self.letter(i))
    }

    pub fn with_letter(self, i: usize, c: u8) -> Code {
        Code((self.0 & !(FIELD << (BITS * i))) | (u128::from(c) << (BITS * i)))
    }

    pub fn delete(self, i: usize) -> Code {
        let low = self.0 & mask(i);
        let high = self.0 >> (BITS * (i + 1));
        Code(low | (high << (BITS * i)))
    }

    pub fn insert(self, i: usize, c: u8) -> Code {
        let low = self.0 & mask(i);
        let high = self.0 >> (BITS * i);
        Code(low | (u128::from(c) << (BITS * i)) | (high << (BITS * (i + 1))))
    }

    pub fn swap(self, i: usize) -> Code {
        let (a, b) = (self.letter(i), self.letter(i + 1));
        self.with_letter(i, b).with_letter(i + 1, a)
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.letters()
            .try_for_each(|c| write!(f, "{}", char::from(b'a' + c - 1)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(w: &str) -> Code {
        Code::encode(w).unwrap()
    }

    #[test]
    fn round_trips_and_edits() {
        assert_eq!(c("word").to_string(), "word");
        assert_eq!(c("word").len(), 4);
        assert_eq!(c("zzzzzzzzzzzzzzzzzzzzzzzzz").len(), 25);
        assert_eq!(c("word").with_letter(0, 3), c("cord"));
        assert_eq!(c("word").delete(0), c("ord"));
        assert_eq!(c("word").delete(3), c("wor"));
        assert_eq!(c("word").insert(4, 19), c("words"));
        assert_eq!(c("ord").insert(0, 23), c("word"));
        assert_eq!(c("word").swap(1), c("wrod"));
        assert_eq!(Code::encode("Word"), None);
        assert_eq!(Code::encode(""), None);
    }
}
