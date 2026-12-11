// 纯逻辑：JSON 排版/压缩、树解析、Base64/URL、MD5/SHA-256、时间戳。
// 不碰任何平台 API，Windows 版和 Linux 版共用。

// ---------------- JSON ----------------

/// 重新缩进（2 空格）或压缩。行为跟 Win32 版一致：只重排，不校验。
pub fn format_json(src: &str, compact: bool) -> String {
    format_json_progress(src, compact, |_, _| {})
}

/// 同上，但每处理 1 MB 回调一次 (已处理字节, 总字节)，用于进度条。
pub fn format_json_progress<F: FnMut(usize, usize)>(src: &str, compact: bool, mut progress: F) -> String {
    let total = src.len();
    let mut seen = 0usize;
    let mut out = String::with_capacity(src.len() + src.len() / 4);
    let mut depth = 0usize;
    let mut in_str = false;
    let mut esc = false;
    let mut prev_sig = '\0';
    let mut pending_space = false;

    let mut last_mb = 0usize;
    for ch in src.chars() {
        seen += ch.len_utf8();
        let mb = seen >> 20;
        if mb != last_mb {
            last_mb = mb;
            progress(seen, total);
        }
        if in_str {
            out.push(ch);
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }

        match ch {
            '"' => {
                if compact {
                    out.push('"');
                } else {
                    if pending_space && !matches!(prev_sig, '{' | '[' | ',' | ':') {
                        out.push(' ');
                    }
                    out.push('"');
                }
                pending_space = false;
                in_str = true;
                prev_sig = '"';
            }
            '{' | '[' => {
                if compact {
                    out.push(ch);
                } else {
                    if pending_space && !matches!(prev_sig, '{' | '[' | ',' | ':') {
                        out.push(' ');
                    }
                    out.push(ch);
                    depth += 1;
                    out.push('\n');
                    out.extend(std::iter::repeat(' ').take(depth * 2));
                }
                pending_space = false;
                depth += if compact { 1 } else { 0 };
                prev_sig = ch;
            }
            '}' | ']' => {
                if compact {
                    depth = depth.saturating_sub(1);
                    out.push(ch);
                } else {
                    depth = depth.saturating_sub(1);
                    out.push('\n');
                    out.extend(std::iter::repeat(' ').take(depth * 2));
                    out.push(ch);
                }
                pending_space = false;
                prev_sig = ch;
            }
            ',' => {
                out.push(',');
                if !compact {
                    out.push('\n');
                    out.extend(std::iter::repeat(' ').take(depth * 2));
                }
                pending_space = false;
                prev_sig = ',';
            }
            ':' => {
                out.push(':');
                if compact {
                    pending_space = false;
                    prev_sig = ':';
                } else {
                    out.push(' ');
                    pending_space = false;
                    prev_sig = ':';
                }
            }
            c if c.is_whitespace() => {
                if compact {
                    continue;
                }
                pending_space = true;
            }
            c => {
                if pending_space && !matches!(prev_sig, '{' | '[' | ',' | ':' | '\0') {
                    out.push(' ');
                }
                pending_space = false;
                out.push(c);
                prev_sig = c;
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub enum JsonNode {
    Object(Vec<(String, JsonNode)>),
    Array(Vec<JsonNode>),
    String(String),
    Number(String),
    Bool(bool),
    Null,
}

struct Parser<'a> {
    it: std::iter::Peekable<std::str::Chars<'a>>,
}

impl<'a> Parser<'a> {
    fn ws(&mut self) {
        while let Some(&c) = self.it.peek() {
            if c.is_whitespace() || c == '\u{feff}' {
                self.it.next();
            } else {
                break;
            }
        }
    }

    fn string(&mut self) -> Result<String, String> {
        let mut s = String::new();
        if self.it.next() != Some('"') {
            return Err("expected string".into());
        }
        loop {
            match self.it.next() {
                None => return Err("unterminated string".into()),
                Some('"') => return Ok(s),
                Some('\\') => match self.it.next() {
                    Some('"') => s.push('"'),
                    Some('\\') => s.push('\\'),
                    Some('/') => s.push('/'),
                    Some('b') => s.push('\u{8}'),
                    Some('f') => s.push('\u{c}'),
                    Some('n') => s.push('\n'),
                    Some('r') => s.push('\r'),
                    Some('t') => s.push('\t'),
                    Some('u') => {
                        let mut hex = String::new();
                        for _ in 0..4 {
                            if let Some(c) = self.it.next() {
                                hex.push(c);
                            }
                        }
                        if let Ok(v) = u32::from_str_radix(&hex, 16) {
                            if let Some(ch) = char::from_u32(v) {
                                s.push(ch);
                            }
                        }
                    }
                    Some(c) => s.push(c),
                    None => return Err("bad escape".into()),
                },
                Some(c) => s.push(c),
            }
        }
    }

    fn value(&mut self) -> Result<JsonNode, String> {
        self.ws();
        match self.it.peek().copied() {
            Some('{') => {
                self.it.next();
                let mut items = Vec::new();
                self.ws();
                if self.it.peek() == Some(&'}') {
                    self.it.next();
                    return Ok(JsonNode::Object(items));
                }
                loop {
                    self.ws();
                    let k = self.string()?;
                    self.ws();
                    if self.it.next() != Some(':') {
                        return Err("expected ':'".into());
                    }
                    let v = self.value()?;
                    items.push((k, v));
                    self.ws();
                    match self.it.next() {
                        Some(',') => continue,
                        Some('}') => return Ok(JsonNode::Object(items)),
                        _ => return Err("expected ',' or '}'".into()),
                    }
                }
            }
            Some('[') => {
                self.it.next();
                let mut items = Vec::new();
                self.ws();
                if self.it.peek() == Some(&']') {
                    self.it.next();
                    return Ok(JsonNode::Array(items));
                }
                loop {
                    items.push(self.value()?);
                    self.ws();
                    match self.it.next() {
                        Some(',') => continue,
                        Some(']') => return Ok(JsonNode::Array(items)),
                        _ => return Err("expected ',' or ']'".into()),
                    }
                }
            }
            Some('"') => Ok(JsonNode::String(self.string()?)),
            Some('t') => {
                if self.it.by_ref().take(4).collect::<String>() == "true" {
                    Ok(JsonNode::Bool(true))
                } else {
                    Err("bad literal".into())
                }
            }
            Some('f') => {
                if self.it.by_ref().take(5).collect::<String>() == "false" {
                    Ok(JsonNode::Bool(false))
                } else {
                    Err("bad literal".into())
                }
            }
            Some('n') => {
                if self.it.by_ref().take(4).collect::<String>() == "null" {
                    Ok(JsonNode::Null)
                } else {
                    Err("bad literal".into())
                }
            }
            Some(_) => {
                let mut num = String::new();
                while let Some(&c) = self.it.peek() {
                    if c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E') {
                        num.push(c);
                        self.it.next();
                    } else {
                        break;
                    }
                }
                if num.is_empty() {
                    Err("unexpected character".into())
                } else {
                    Ok(JsonNode::Number(num))
                }
            }
            None => Err("unexpected end".into()),
        }
    }
}

pub fn parse_json(src: &str) -> Result<JsonNode, String> {
    let mut p = Parser { it: src.chars().peekable() };
    p.value()
}

// ---------------- 编解码 / 哈希 ----------------

const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(B64[(n >> 6) as usize & 63] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64[n as usize & 63] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn b64_decode(s: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut buf: u32 = 0;
    let mut bits = 0u32;
    for c in s.chars() {
        if c == '=' || c.is_whitespace() {
            if c == '=' {
                break;
            }
            continue;
        }
        let v = match c {
            'A'..='Z' => c as u32 - 'A' as u32,
            'a'..='z' => c as u32 - 'a' as u32 + 26,
            '0'..='9' => c as u32 - '0' as u32 + 52,
            '+' => 62,
            '/' => 63,
            _ => return Err(format!("非法字符: {c}")),
        };
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Ok(out)
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(*b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

pub fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hi = (bytes[i + 1] as char).to_digit(16);
                let lo = (bytes[i + 2] as char).to_digit(16);
                if let (Some(h), Some(l)) = (hi, lo) {
                    out.push((h * 16 + l) as u8);
                    i += 3;
                    continue;
                }
                out.push(bytes[i]);
                i += 1;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn md5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6,
        10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let (mut a0, mut b0, mut c0, mut d0) = (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);

    for chunk in msg.chunks(64) {
        let mut m = [0u32; 16];
        for (i, w) in chunk.chunks(4).enumerate() {
            m[i] = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | (!b & d), i),
                16..=31 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let tmp = d;
            d = c;
            c = b;
            let sum = a
                .wrapping_add(f)
                .wrapping_add(K[i])
                .wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = tmp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = String::with_capacity(32);
    for v in [a0, b0, c0, d0] {
        for b in v.to_le_bytes() {
            out.push_str(&format!("{:02x}", b));
        }
    }
    out
}

pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    h.iter().map(|v| format!("{:08x}", v)).collect()
}

// ---------------- 时间戳 ----------------

pub fn ts_to_strings(ts: i64) -> (String, String) {
    let utc = chrono::DateTime::from_timestamp(ts, 0)
        .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|| "out of range".into());
    let local = chrono::DateTime::from_timestamp(ts, 0)
        .map(|d| {
            use chrono::TimeZone;
            chrono::Local
                .timestamp_opt(d.timestamp(), 0)
                .single()
                .map(|l| l.format("%Y-%m-%d %H:%M:%S").to_string())
                .unwrap_or_else(|| "out of range".into())
        })
        .unwrap_or_else(|| "out of range".into());
    (local, utc)
}

pub fn date_to_ts(s: &str, as_utc: bool) -> Result<i64, String> {
    let cleaned = s.trim().replace('T', " ");
    let cleaned = cleaned.trim_end_matches('Z').trim();
    let naive = chrono::NaiveDateTime::parse_from_str(cleaned, "%Y-%m-%d %H:%M:%S")
        .map_err(|_| "日期格式应为 YYYY-MM-DD HH:MM:SS".to_string())?;
    if as_utc {
        Ok(naive.and_utc().timestamp())
    } else {
        use chrono::TimeZone;
        chrono::Local
            .from_local_datetime(&naive)
            .single()
            .map(|d| d.timestamp())
            .ok_or_else(|| "本地时间无法解析".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_format_basic() {
        let out = format_json(r#"{"a":1,"b":[1,2]}"#, false);
        assert_eq!(out, "{\n  \"a\": 1,\n  \"b\": [\n    1,\n    2\n  ]\n}");
    }

    #[test]
    fn json_compact() {
        let out = format_json("{ \"a\" : 1 }", true);
        assert_eq!(out, "{\"a\":1}");
    }

    #[test]
    fn json_keeps_string_spaces() {
        let out = format_json(r#"{ "s" : "a  b" }"#, true);
        assert_eq!(out, r#"{"s":"a  b"}"#);
    }

    #[test]
    fn json_parse_tree() {
        let n = parse_json(r#"{"a":[1,true,null,"x"]}"#).unwrap();
        match n {
            JsonNode::Object(items) => {
                assert_eq!(items.len(), 1);
                assert_eq!(items[0].0, "a");
                match &items[0].1 {
                    JsonNode::Array(v) => assert_eq!(v.len(), 4),
                    _ => panic!("expected array"),
                }
            }
            _ => panic!("expected object"),
        }
    }

    #[test]
    fn base64_roundtrip() {
        for s in ["", "a", "ab", "abc", "中文", "hello world"] {
            let e = b64_encode(s.as_bytes());
            let d = b64_decode(&e).unwrap();
            assert_eq!(String::from_utf8_lossy(&d), s);
        }
    }

    #[test]
    fn url_roundtrip() {
        let s = "a b/中文?=&";
        assert_eq!(url_decode(&url_encode(s)), s);
    }

    #[test]
    fn md5_known_vectors() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
    }

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn timestamp_roundtrip_utc() {
        let ts = 1796047685;
        let (_local, utc) = ts_to_strings(ts);
        assert_eq!(utc, "2026-11-30 14:08:05");
        assert_eq!(date_to_ts("2026-11-30 14:08:05", true).unwrap(), ts);
    }
}
