use crate::recall::tokenize;

pub const DIM: usize = 128;

/// Stable identifier for the current embedding algorithm and dimension.
/// Stored alongside vectors so a model swap re-embeds the library once.
pub const EMBED_MODEL_ID: &str = "hashed-trigram-v1-128";
pub const EMBED_DIMS: i64 = DIM as i64;

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Deterministic local hashed embedding over tokens and character trigrams.
/// Zero external dependencies; can be swapped for fastembed later without schema change.
pub fn embed(text: &str) -> Vec<f32> {
    let mut v = vec![0f32; DIM];
    let tokens = tokenize(text);
    for t in &tokens {
        let h = fnv1a(t.as_bytes());
        let idx = (h as usize) % DIM;
        let sign = if (h >> 63) & 1 == 0 { 1.0 } else { -1.0 };
        v[idx] += sign;
        let padded = format!("^{t}$");
        let chars: Vec<char> = padded.chars().collect();
        if chars.len() >= 3 {
            for w in chars.windows(3) {
                let tri: String = w.iter().collect();
                let h2 = fnv1a(tri.as_bytes());
                let idx2 = (h2 as usize) % DIM;
                let sign2 = if (h2 >> 63) & 1 == 0 { 1.0 } else { -1.0 };
                v[idx2] += 0.35 * sign2;
            }
        }
    }
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        for x in v.iter_mut() {
            *x /= norm;
        }
    }
    v
}

/// Embedding entry point used by store/recall.
/// Single swap point: replace with an ONNX/Model2Vec implementation without schema changes.
pub fn embed_text(text: &str) -> Vec<f32> {
    embed(text)
}

pub fn cosine(a: &[f32], b: &[f32]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mut dot = 0f64;
    for i in 0..a.len() {
        dot += a[i] as f64 * b[i] as f64;
    }
    dot.clamp(-1.0, 1.0)
}

pub fn to_bytes(v: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 4);
    for x in v {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out
}

pub fn from_bytes(b: &[u8]) -> Vec<f32> {
    b.as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect()
}
