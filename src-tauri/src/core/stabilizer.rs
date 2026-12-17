//! Streaming transcript stabiliser (local agreement).
//!
//! The recogniser re-transcribes a sliding audio window several times per
//! second. Each pass yields a hypothesis for the whole window. A word becomes
//! *committed* once two consecutive passes agree on it (and on everything
//! before it); the rest is *tentative* and may still change. Committed words
//! are never revised, which keeps the preview from jumping.
//!
//! When the window is trimmed at a segment boundary, the committed words that
//! belonged to the dropped audio leave the window but stay in the transcript.

/// Lowercased word without surrounding punctuation, for comparisons only.
pub fn norm(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()
}

#[derive(Debug, Default, Clone)]
pub struct Stabilizer {
    /// Words whose audio has left the window: final, never re-decoded.
    fixed: Vec<String>,
    /// Committed words at the start of the current window (preview only:
    /// the final pass over the window is authoritative).
    window: Vec<String>,
    /// Uncommitted words of the previous pass.
    previous: Vec<String>,
    tentative: Vec<String>,
}

impl Stabilizer {
    pub fn new() -> Self {
        Self::default()
    }

    fn committed(&self) -> impl Iterator<Item = &String> {
        self.fixed.iter().chain(self.window.iter())
    }
    pub fn committed_text(&self) -> String {
        self.committed().map(String::as_str).collect::<Vec<_>>().join(" ")
    }
    /// Text whose audio is no longer in the window (safe decoder context).
    pub fn fixed_text(&self) -> String {
        self.fixed.join(" ")
    }
    pub fn tentative_text(&self) -> String {
        self.tentative.join(" ")
    }
    pub fn committed_words(&self) -> usize {
        self.fixed.len() + self.window.len()
    }
    pub fn window_committed(&self) -> usize {
        self.window.len()
    }

    /// Index in `hyp` where the uncommitted part starts. Normally it is the
    /// number of committed window words, but the recogniser may merge or
    /// split an earlier word ("Nest JS" → "NestJS"), so we re-align on the
    /// last committed words before falling back to the count.
    fn align(&self, hyp: &[String]) -> usize {
        let n = self.window.len();
        if n == 0 {
            return 0;
        }
        let window = &self.window;
        let matches_at = |end: usize, k: usize| -> bool {
            k <= end && (0..k).all(|i| norm(&hyp[end - 1 - i]) == norm(&window[window.len() - 1 - i]))
        };
        // Prefer the longest anchor, then the position closest to `n`.
        for k in (1..=n.min(3)).rev() {
            for delta in 0..=3usize {
                let candidates = if delta == 0 { [Some(n), None] } else { [n.checked_sub(delta), n.checked_add(delta)] };
                for end in candidates.into_iter().flatten() {
                    if end >= 1 && end <= hyp.len() && matches_at(end, k) {
                        return end;
                    }
                }
            }
        }
        n.min(hyp.len())
    }

    /// Feed one hypothesis for the current window. Returns `true` if the
    /// visible text changed.
    pub fn push(&mut self, hyp: &[String]) -> bool {
        let start = self.align(hyp);
        let current: Vec<String> = hyp[start..].to_vec();
        let agree = self
            .previous
            .iter()
            .zip(&current)
            .take_while(|(a, b)| norm(a) == norm(b) && !norm(a).is_empty())
            .count();
        let before = (self.window.len(), self.tentative.clone());
        self.window.extend(current[..agree].iter().cloned());
        self.tentative = current[agree..].to_vec();
        self.previous = self.tentative.clone();
        before != (self.window.len(), self.tentative.clone())
    }

    /// The window lost its first `dropped` committed words (audio trimmed at
    /// a segment boundary); they become final.
    pub fn trim_window(&mut self, dropped: usize) {
        let k = dropped.min(self.window.len());
        self.fixed.extend(self.window.drain(..k));
    }

    /// Final pass over the remaining window: it replaces the window's preview
    /// words. Returns the full transcript.
    pub fn finish(&mut self, hyp: &[String]) -> String {
        self.window = hyp.to_vec();
        self.previous.clear();
        self.tentative.clear();
        self.committed_text()
    }

    /// Finish without a final pass (e.g. nothing left to decode): tentative
    /// words are kept, since they are the best available hypothesis.
    pub fn finish_with_tentative(&mut self) -> String {
        let t = std::mem::take(&mut self.tentative);
        self.window.extend(t);
        self.previous.clear();
        self.committed_text()
    }

    /// Freeze everything shown so far (window restart without a boundary).
    pub fn freeze(&mut self) {
        self.finish_with_tentative();
        self.fixed.append(&mut self.window);
    }
}

pub fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<String> {
        words(s)
    }

    #[test]
    fn commits_only_agreed_prefix() {
        let mut s = Stabilizer::new();
        s.push(&w("revisá el"));
        assert_eq!(s.committed_text(), "");
        assert_eq!(s.tentative_text(), "revisá el");
        s.push(&w("revisá el middle"));
        assert_eq!(s.committed_text(), "revisá el");
        assert_eq!(s.tentative_text(), "middle");
        s.push(&w("revisá el middleware de"));
        assert_eq!(s.committed_text(), "revisá el");
        assert_eq!(s.tentative_text(), "middleware de");
        s.push(&w("revisá el middleware de auth"));
        assert_eq!(s.committed_text(), "revisá el middleware de");
    }

    #[test]
    fn committed_text_never_changes() {
        let mut s = Stabilizer::new();
        s.push(&w("agregá un test"));
        s.push(&w("agregá un test para"));
        let c = s.committed_text();
        s.push(&w("Agregué un tes para el refresh"));
        assert!(s.committed_text().starts_with(&c));
    }

    #[test]
    fn intentional_repetitions_survive() {
        let mut s = Stabilizer::new();
        s.push(&w("muy muy importante"));
        s.push(&w("muy muy importante"));
        assert_eq!(s.finish(&w("muy muy importante")), "muy muy importante");
    }

    #[test]
    fn negation_is_preserved_through_merge() {
        let mut s = Stabilizer::new();
        s.push(&w("no borres"));
        s.push(&w("no borres la"));
        assert_eq!(s.finish(&w("no borres la tabla")), "no borres la tabla");
    }

    #[test]
    fn trimming_keeps_committed_words() {
        let mut s = Stabilizer::new();
        s.push(&w("uno dos tres"));
        s.push(&w("uno dos tres cuatro"));
        assert_eq!(s.committed_text(), "uno dos tres");
        // Audio for "uno dos" removed from the window.
        s.trim_window(2);
        s.push(&w("tres cuatro cinco"));
        assert_eq!(s.committed_text(), "uno dos tres cuatro");
        assert_eq!(s.finish(&w("tres cuatro cinco seis")), "uno dos tres cuatro cinco seis");
    }

    #[test]
    fn final_pass_replaces_misaligned_preview_without_duplicates() {
        let mut s = Stabilizer::new();
        s.push(&w("Revisión. el"));
        s.push(&w("Revisión. el midle"));
        assert_eq!(s.committed_text(), "Revisión. el");
        s.push(&w("Revisá el middleware de"));
        let text = s.finish(&w("Revisá el middleware de autenticación"));
        assert_eq!(text, "Revisá el middleware de autenticación");
    }

    #[test]
    fn realigns_when_earlier_words_merge() {
        let mut s = Stabilizer::new();
        s.push(&w("usamos Nest JS con"));
        s.push(&w("usamos Nest JS con Postgres"));
        assert_eq!(s.committed_text(), "usamos Nest JS con");
        // Same audio, the recogniser now merges two words into one.
        s.push(&w("usamos NestJS con Postgres y"));
        assert_eq!(s.committed_text(), "usamos Nest JS con Postgres");
        assert_eq!(s.tentative_text(), "y");
    }

    #[test]
    fn final_pass_without_new_words_keeps_transcript() {
        let mut s = Stabilizer::new();
        s.push(&w("hola"));
        s.push(&w("hola mundo"));
        // The final pass is authoritative for the window.
        assert_eq!(s.finish(&w("hola")), "hola");
        let mut s = Stabilizer::new();
        s.push(&w("hola mundo"));
        assert_eq!(s.finish_with_tentative(), "hola mundo");
    }
}
