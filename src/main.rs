//! era835-check <files...> [--fee fee.csv] [--json]: balance-check and score 835 files.
use era835::*;
fn main() {
    let mut files = Vec::new();
    let mut fee = String::new();
    let mut json = false;
    let mut a = std::env::args().skip(1);
    while let Some(x) = a.next() {
        if x == "--fee" { fee = std::fs::read_to_string(a.next().unwrap()).unwrap(); }
        else if x == "--json" { json = true; }
        else { files.push(x); }
    }
    let mut per_file_fail = 0;
    let mut inputs = Vec::new();
    for f in &files {
        let raw = String::from_utf8_lossy(&std::fs::read(f).unwrap()).into_owned();
        let rem = parse(&raw);
        let mut ck = 0; let mut bad = Vec::new();
        let mut nclaims = 0; let mut paid = 0i64; let mut bpr = 0i64;
        for r in &rem { let (c, b) = balance(r); ck += c; bad.extend(b); nclaims += r.claims.len(); paid += r.claims.iter().map(|c| c.paid).sum::<i64>(); bpr += r.payment; }
        if !json {
            println!("{}\t{} ST\t{} claims\tBPR {}\tCLP04 {}\t{} checks\t{}", f, rem.len(), nclaims, fmt_cents(bpr), fmt_cents(paid), ck,
                if bad.is_empty() { "BALANCED".to_string() } else { format!("IMBALANCED: {}", bad.iter().map(|b| format!("{} {} exp {} got {}", b.level, b.id, fmt_cents(b.expected), fmt_cents(b.actual))).collect::<Vec<_>>().join("; ")) });
        }
        if !bad.is_empty() { per_file_fail += 1; }
        inputs.push((f.clone(), raw));
    }
    let rep = analyze(&inputs, &fee);
    if json { println!("{}", report_json(&rep)); }
    else { eprintln!("files {} / balanced {} / findings {}", files.len(), files.len() - per_file_fail, rep.findings.len()); }
}
