//! Minimal JSON writer (keeps the wasm dependency-free).
pub fn quote(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}
pub fn arr<I: Iterator<Item = String>>(it: I) -> String {
    let v: Vec<String> = it.collect();
    format!("[{}]", v.join(","))
}
pub struct Obj(Vec<String>);
impl Obj {
    pub fn new() -> Self { Obj(Vec::new()) }
    pub fn str(&mut self, k: &str, v: &str) { self.0.push(format!("{}:{}", quote(k), quote(v))); }
    pub fn num(&mut self, k: &str, v: i64) { self.0.push(format!("{}:{}", quote(k), v)); }
    pub fn raw(&mut self, k: &str, v: &str) { self.0.push(format!("{}:{}", quote(k), v)); }
    pub fn end(self) -> String { format!("{{{}}}", self.0.join(",")) }
}
