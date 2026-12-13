//! era835: X12 835 (Health Care Claim Payment/Advice) parser, balancing checker and
//! denial/underpayment scorecard. No dependencies; compiles to wasm32-unknown-unknown so
//! remittance data (PHI) never leaves the browser.
//!
//! Amounts are held as integer cents (i64) so balancing is exact.

use std::collections::BTreeMap;

pub mod codes;
pub mod json;

// ---------------------------------------------------------------- amounts

/// Parse an X12 decimal ("186", "-12123.66", ".5", "+3.10") into cents.
/// More than 2 fraction digits are rounded half away from zero.
pub fn cents(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let (neg, body) = match s.as_bytes()[0] {
        b'-' => (true, &s[1..]),
        b'+' => (false, &s[1..]),
        _ => (false, s),
    };
    let (ip, fp) = match body.find('.') {
        Some(i) => (&body[..i], &body[i + 1..]),
        None => (body, ""),
    };
    if ip.is_empty() && fp.is_empty() {
        return None;
    }
    if !ip.bytes().all(|b| b.is_ascii_digit()) || !fp.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut v: i64 = if ip.is_empty() { 0 } else { ip.parse().ok()? };
    v = v.checked_mul(100)?;
    let fb = fp.as_bytes();
    let d = |i: usize| -> i64 { fb.get(i).map(|b| (b - b'0') as i64).unwrap_or(0) };
    v += d(0) * 10 + d(1);
    if d(2) >= 5 {
        v += 1;
    }
    Some(if neg { -v } else { v })
}

pub fn fmt_cents(c: i64) -> String {
    let sign = if c < 0 { "-" } else { "" };
    let a = c.unsigned_abs();
    format!("{}{}.{:02}", sign, a / 100, a % 100)
}

// ---------------------------------------------------------------- tokenizer

#[derive(Debug, Clone, Copy)]
pub struct Delims {
    pub element: u8,
    pub component: u8,
    pub segment: u8,
}

/// Split raw bytes into segments of elements. Delimiters come from the ISA header
/// (fixed-width: element at byte 3, component at 104, segment terminator at 105);
/// files without an ISA (bare ST..SE fragments) fall back to * : ~.
pub fn tokenize(raw: &str) -> (Delims, Vec<Vec<String>>) {
    let t = raw.trim_start_matches('\u{feff}').trim_start();
    let b = t.as_bytes();
    let mut d = Delims { element: b'*', component: b':', segment: b'~' };
    if b.len() >= 106 && &b[..3] == b"ISA" {
        d.element = b[3];
        // ISA is fixed width, but tolerate files whose ISA16 isn't at 104 by walking
        // to the 16th element separator.
        let mut n = 0;
        let mut idx = None;
        for (i, &c) in b.iter().enumerate() {
            if c == d.element {
                n += 1;
                if n == 16 {
                    idx = Some(i + 1);
                    break;
                }
            }
        }
        if let Some(i) = idx {
            if i + 1 < b.len() {
                d.component = b[i];
                d.segment = b[i + 1];
            }
        }
    }
    let seg_is_newline = d.segment == b'\n' || d.segment == b'\r';
    let cleaned: String = if seg_is_newline {
        t.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        t.chars().filter(|&c| c != '\r' && c != '\n').collect()
    };
    let segsep = if seg_is_newline { '\n' } else { d.segment as char };
    let mut segs = Vec::new();
    for s in cleaned.split(segsep) {
        let s = s.trim();
        if s.is_empty() {
            continue;
        }
        let els: Vec<String> = s.split(d.element as char).map(|e| e.to_string()).collect();
        segs.push(els);
    }
    (d, segs)
}

// ---------------------------------------------------------------- model

#[derive(Debug, Clone, Default)]
pub struct Adj {
    pub group: String,
    pub reason: String,
    pub amount: i64,
}

#[derive(Debug, Clone, Default)]
pub struct Service {
    pub proc_code: String,
    pub modifiers: Vec<String>,
    pub charge: i64,
    pub paid: i64,
    pub units: f64,
    pub date: String,
    pub adjs: Vec<Adj>,
    pub remarks: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Claim {
    pub id: String,
    pub status: String,
    pub charge: i64,
    pub paid: i64,
    pub patient_resp: i64,
    pub filing: String,
    pub payer_claim_no: String,
    pub patient: String,
    pub date: String,
    pub adjs: Vec<Adj>,
    pub remarks: Vec<String>,
    pub services: Vec<Service>,
}

#[derive(Debug, Clone, Default)]
pub struct Remit {
    pub st_control: String,
    pub payer: String,
    pub payer_id: String,
    pub payer_addr: String,
    pub payee: String,
    pub payee_npi: String,
    pub payment: i64,
    pub payment_method: String,
    pub trace: String,
    pub pay_date: String,
    pub claims: Vec<Claim>,
    pub plb: Vec<(String, i64)>,
}

fn el(seg: &[String], i: usize) -> &str {
    seg.get(i).map(|s| s.as_str()).unwrap_or("")
}

fn amt(seg: &[String], i: usize) -> i64 {
    cents(el(seg, i)).unwrap_or(0)
}

fn push_cas(seg: &[String], out: &mut Vec<Adj>) {
    let group = el(seg, 1).to_string();
    // CAS02/03/04, 05/06/07, ... up to 6 reason triplets
    let mut i = 2;
    while i + 1 < seg.len() && i <= 17 {
        let r = el(seg, i);
        if !r.is_empty() {
            out.push(Adj { group: group.clone(), reason: r.to_string(), amount: amt(seg, i + 1) });
        }
        i += 3;
    }
}

pub fn parse(raw: &str) -> Vec<Remit> {
    let (d, segs) = tokenize(raw);
    let comp = d.component as char;
    let mut out: Vec<Remit> = Vec::new();
    let mut cur: Option<Remit> = None;
    let mut n1 = String::new();

    for seg in &segs {
        let id = el(seg, 0);
        match id {
            "ST" => {
                if let Some(r) = cur.take() {
                    out.push(r);
                }
                cur = Some(Remit { st_control: el(seg, 2).to_string(), ..Default::default() });
                n1.clear();
            }
            "SE" => {
                if let Some(r) = cur.take() {
                    out.push(r);
                }
            }
            _ => {}
        }
        let r = match cur.as_mut() {
            Some(r) => r,
            None => continue,
        };
        match id {
            "BPR" => {
                let mut a = amt(seg, 2);
                if el(seg, 3) == "D" {
                    a = -a;
                }
                r.payment = a;
                r.payment_method = el(seg, 4).to_string();
                let dt = el(seg, 16);
                if !dt.is_empty() {
                    r.pay_date = dt.to_string();
                }
            }
            "TRN" => {
                if r.trace.is_empty() {
                    r.trace = el(seg, 2).to_string();
                }
            }
            "N1" => {
                n1 = el(seg, 1).to_string();
                if n1 == "PR" {
                    r.payer = el(seg, 2).to_string();
                    if !el(seg, 4).is_empty() {
                        r.payer_id = el(seg, 4).to_string();
                    }
                } else if n1 == "PE" {
                    r.payee = el(seg, 2).to_string();
                    if el(seg, 3) == "XX" {
                        r.payee_npi = el(seg, 4).to_string();
                    }
                }
            }
            "N3" if n1 == "PR" && r.claims.is_empty() => {
                r.payer_addr = seg[1..].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" ");
            }
            "N4" if n1 == "PR" && r.claims.is_empty() => {
                let city = format!("{}, {} {}", el(seg, 1), el(seg, 2), el(seg, 3));
                r.payer_addr = if r.payer_addr.is_empty() { city } else { format!("{}, {}", r.payer_addr, city) };
            }
            "REF" if n1 == "PR" && r.claims.is_empty() && el(seg, 1) == "2U" && r.payer_id.is_empty() => {
                r.payer_id = el(seg, 2).to_string();
            }
            "CLP" => {
                n1.clear();
                r.claims.push(Claim {
                    id: el(seg, 1).to_string(),
                    status: el(seg, 2).to_string(),
                    charge: amt(seg, 3),
                    paid: amt(seg, 4),
                    patient_resp: amt(seg, 5),
                    filing: el(seg, 6).to_string(),
                    payer_claim_no: el(seg, 7).to_string(),
                    ..Default::default()
                });
            }
            "NM1" => {
                if let Some(c) = r.claims.last_mut() {
                    if el(seg, 1) == "QC" && c.patient.is_empty() {
                        let nm = format!("{} {}", el(seg, 4), el(seg, 3));
                        c.patient = nm.trim().to_string();
                    }
                }
            }
            "SVC" => {
                if let Some(c) = r.claims.last_mut() {
                    let parts: Vec<&str> = el(seg, 1).split(comp).collect();
                    let units = el(seg, 5).parse::<f64>().unwrap_or(1.0);
                    c.services.push(Service {
                        proc_code: parts.get(1).unwrap_or(&"").to_string(),
                        modifiers: parts.iter().skip(2).filter(|m| !m.is_empty()).map(|m| m.to_string()).collect(),
                        charge: amt(seg, 2),
                        paid: amt(seg, 3),
                        units: if units > 0.0 { units } else { 1.0 },
                        ..Default::default()
                    });
                }
            }
            "DTM" => {
                if let Some(c) = r.claims.last_mut() {
                    let q = el(seg, 1);
                    let v = el(seg, 2).to_string();
                    match (q, c.services.last_mut()) {
                        ("472", Some(s)) => s.date = v,
                        ("232", _) | ("050", _) if c.date.is_empty() => c.date = v,
                        _ => {}
                    }
                } else if el(seg, 1) == "405" && r.pay_date.is_empty() {
                    r.pay_date = el(seg, 2).to_string();
                }
            }
            "CAS" => {
                if let Some(c) = r.claims.last_mut() {
                    match c.services.last_mut() {
                        Some(s) => push_cas(seg, &mut s.adjs),
                        None => push_cas(seg, &mut c.adjs),
                    }
                }
            }
            "LQ" => {
                if let Some(s) = r.claims.last_mut().and_then(|c| c.services.last_mut()) {
                    s.remarks.push(el(seg, 2).to_string());
                }
            }
            "MOA" | "MIA" => {
                if let Some(c) = r.claims.last_mut() {
                    for v in seg.iter().skip(1) {
                        if v.len() >= 2 && v.len() <= 6 && v.as_bytes()[0].is_ascii_uppercase() && v.bytes().skip(1).all(|b| b.is_ascii_digit()) {
                            c.remarks.push(v.clone());
                        }
                    }
                }
            }
            "PLB" => {
                let mut i = 3;
                while i + 1 < seg.len() {
                    let code = el(seg, i).split(comp).next().unwrap_or("").to_string();
                    if !code.is_empty() {
                        r.plb.push((code, amt(seg, i + 1)));
                    }
                    i += 2;
                }
            }
            _ => {}
        }
    }
    if let Some(r) = cur.take() {
        out.push(r);
    }
    out
}

// ---------------------------------------------------------------- balancing

#[derive(Debug, Clone)]
pub struct Imbalance {
    pub level: &'static str,
    pub id: String,
    pub expected: i64,
    pub actual: i64,
}

pub fn sum_adj(a: &[Adj]) -> i64 {
    a.iter().map(|x| x.amount).sum()
}

/// X12 835 balancing rules (005010X221A1 section 1.10.2):
///  service:     SVC02 - sum(service CAS) = SVC03
///  claim:       CLP03 - sum(claim CAS) - sum(all service CAS) = CLP04
///  transaction: sum(CLP04) - sum(PLB adjustments) = BPR02
pub fn balance(r: &Remit) -> (usize, Vec<Imbalance>) {
    let mut checks = 0;
    let mut bad = Vec::new();
    for c in &r.claims {
        for s in &c.services {
            if !s.adjs.is_empty() || s.charge == s.paid {
                checks += 1;
                let exp = s.charge - sum_adj(&s.adjs);
                if exp != s.paid {
                    bad.push(Imbalance { level: "service", id: format!("{}/{}", c.id, s.proc_code), expected: exp, actual: s.paid });
                }
            }
        }
        checks += 1;
        let svc_adj: i64 = c.services.iter().map(|s| sum_adj(&s.adjs)).sum();
        let exp = c.charge - sum_adj(&c.adjs) - svc_adj;
        if exp != c.paid {
            bad.push(Imbalance { level: "claim", id: c.id.clone(), expected: exp, actual: c.paid });
        }
    }
    checks += 1;
    let paid: i64 = r.claims.iter().map(|c| c.paid).sum();
    let plb: i64 = r.plb.iter().map(|p| p.1).sum();
    let exp = paid - plb;
    if exp != r.payment {
        bad.push(Imbalance { level: "transaction", id: if r.trace.is_empty() { r.st_control.clone() } else { r.trace.clone() }, expected: exp, actual: r.payment });
    }
    (checks, bad)
}

// ---------------------------------------------------------------- scorecard

#[derive(Debug, Clone, Default)]
pub struct PayerStats {
    pub payer: String,
    pub claims: usize,
    pub denied: usize,
    pub billed: i64,
    pub paid: i64,
    pub patient_resp: i64,
    pub contractual: i64,
    pub denied_charges: i64,
    pub underpaid: i64,
    pub reasons: BTreeMap<String, (usize, i64)>,
}

#[derive(Debug, Clone)]
pub struct Finding {
    pub kind: &'static str, // "denial" | "underpayment"
    pub payer: String,
    pub payer_addr: String,
    pub payer_id: String,
    pub payee: String,
    pub payee_npi: String,
    pub claim_id: String,
    pub payer_claim_no: String,
    pub patient: String,
    pub date: String,
    pub proc_code: String,
    pub charge: i64,
    pub paid: i64,
    pub at_stake: i64,
    pub carcs: Vec<String>,
    pub rarcs: Vec<String>,
    pub category: &'static str,
}

/// fee schedule lines: "CPT,expected_allowed_per_unit" (all payers) or
/// "payer_id_or_name,CPT,expected_allowed_per_unit" (one payer). Header optional.
pub fn parse_fee_schedule(s: &str) -> BTreeMap<String, i64> {
    let mut m = BTreeMap::new();
    for line in s.lines() {
        let f: Vec<&str> = line.split(|c| c == ',' || c == '\t' || c == ';').map(|x| x.trim().trim_matches('"')).collect();
        let (key, v) = match f.len() {
            2 => (f[0].to_string(), f[1]),
            n if n >= 3 => (format!("{}|{}", f[0].to_uppercase(), f[1]), f[2]),
            _ => continue,
        };
        if let Some(c) = cents(v.trim_start_matches('$')) {
            m.insert(key, c);
        }
    }
    m
}

fn fee_lookup(fs: &BTreeMap<String, i64>, r: &Remit, cpt: &str) -> Option<i64> {
    for p in [&r.payer_id, &r.payer] {
        if !p.is_empty() {
            if let Some(v) = fs.get(&format!("{}|{}", p.to_uppercase(), cpt)) {
                return Some(*v);
            }
        }
    }
    fs.get(cpt).copied()
}

fn is_denied_claim(c: &Claim) -> bool {
    c.status == "4" || (c.paid == 0 && c.charge > 0 && c.status != "22" && c.patient_resp == 0)
}

pub struct Report {
    pub files: usize,
    pub remits: usize,
    pub claims: usize,
    pub checks: usize,
    pub imbalances: Vec<(String, Imbalance)>,
    pub payers: Vec<PayerStats>,
    pub findings: Vec<Finding>,
}

pub fn analyze(inputs: &[(String, String)], fee_schedule: &str) -> Report {
    let fs = parse_fee_schedule(fee_schedule);
    let mut payers: BTreeMap<String, PayerStats> = BTreeMap::new();
    let mut findings = Vec::new();
    let mut imbalances = Vec::new();
    let (mut checks, mut nrem, mut nclaims) = (0, 0, 0);
    for (name, raw) in inputs {
        for r in parse(raw) {
            nrem += 1;
            let (ck, bad) = balance(&r);
            checks += ck;
            for b in bad {
                imbalances.push((name.clone(), b));
            }
            let pname = if r.payer.is_empty() { "(unknown payer)".to_string() } else { r.payer.clone() };
            let st = payers.entry(pname.clone()).or_insert_with(|| PayerStats { payer: pname.clone(), ..Default::default() });
            for c in &r.claims {
                nclaims += 1;
                if c.status == "22" {
                    continue; // reversals of earlier payments aren't new outcomes
                }
                st.claims += 1;
                st.billed += c.charge;
                st.paid += c.paid;
                let all: Vec<&Adj> = c.adjs.iter().chain(c.services.iter().flat_map(|s| s.adjs.iter())).collect();
                for a in &all {
                    if a.group == "PR" {
                        st.patient_resp += a.amount;
                    }
                    if a.group == "CO" && a.reason == "45" {
                        st.contractual += a.amount;
                    }
                    if !(a.group == "CO" && a.reason == "45") && a.group != "PR" {
                        let e = st.reasons.entry(format!("{}-{}", a.group, a.reason)).or_insert((0, 0));
                        e.0 += 1;
                        e.1 += a.amount;
                    }
                }
                let base = |kind, proc_code: &str, charge, paid, at_stake, carcs: Vec<String>, rarcs: Vec<String>, cat| Finding {
                    kind,
                    payer: pname.clone(),
                    payer_addr: r.payer_addr.clone(),
                    payer_id: r.payer_id.clone(),
                    payee: r.payee.clone(),
                    payee_npi: r.payee_npi.clone(),
                    claim_id: c.id.clone(),
                    payer_claim_no: c.payer_claim_no.clone(),
                    patient: c.patient.clone(),
                    date: c.date.clone(),
                    proc_code: proc_code.to_string(),
                    charge,
                    paid,
                    at_stake,
                    carcs,
                    rarcs,
                    category: cat,
                };
                let denial_reasons = |adjs: &[&Adj]| -> Vec<String> {
                    let mut v: Vec<String> = adjs
                        .iter()
                        .filter(|a| a.group != "PR" && !(a.group == "CO" && a.reason == "45") && a.amount > 0)
                        .map(|a| format!("{}-{}", a.group, a.reason))
                        .collect();
                    v.dedup();
                    v
                };
                if is_denied_claim(c) {
                    st.denied += 1;
                    st.denied_charges += c.charge;
                    let carcs = denial_reasons(&all);
                    let mut rarcs = c.remarks.clone();
                    for s in &c.services {
                        rarcs.extend(s.remarks.iter().cloned());
                    }
                    let cat = codes::category(carcs.first().map(|s| s.as_str()).unwrap_or(""));
                    let pc = c.services.first().map(|s| s.proc_code.as_str()).unwrap_or("");
                    findings.push(base("denial", pc, c.charge, c.paid, c.charge, carcs, rarcs, cat));
                    continue;
                }
                // line-level denials inside a paid claim, and underpayments
                for s in &c.services {
                    let sv: Vec<&Adj> = s.adjs.iter().collect();
                    if s.paid == 0 && s.charge > 0 {
                        let carcs = denial_reasons(&sv);
                        let pr: i64 = s.adjs.iter().filter(|a| a.group == "PR").map(|a| a.amount).sum();
                        if !carcs.is_empty() && pr == 0 {
                            let cat = codes::category(&carcs[0]);
                            st.denied_charges += s.charge;
                            findings.push(base("denial", &s.proc_code, s.charge, 0, s.charge, carcs, s.remarks.clone(), cat));
                            continue;
                        }
                    }
                    if let Some(exp_unit) = fee_lookup(&fs, &r, &s.proc_code) {
                        let allowed = s.paid + s.adjs.iter().filter(|a| a.group == "PR").map(|a| a.amount).sum::<i64>();
                        let expected = ((exp_unit as f64) * s.units).round() as i64;
                        let expected = expected.min(s.charge);
                        if allowed + 1 < expected {
                            let gap = expected - allowed;
                            st.underpaid += gap;
                            let carcs = s.adjs.iter().filter(|a| a.group != "PR").map(|a| format!("{}-{}", a.group, a.reason)).collect();
                            findings.push(base("underpayment", &s.proc_code, s.charge, s.paid, gap, carcs, s.remarks.clone(), "underpayment"));
                        }
                    }
                }
            }
        }
    }
    let mut payers: Vec<PayerStats> = payers.into_values().filter(|p| p.claims > 0).collect();
    payers.sort_by(|a, b| (b.denied_charges + b.underpaid).cmp(&(a.denied_charges + a.underpaid)).then(a.payer.cmp(&b.payer)));
    findings.sort_by(|a, b| b.at_stake.cmp(&a.at_stake));
    Report { files: inputs.len(), remits: nrem, claims: nclaims, checks, imbalances, payers, findings }
}

pub fn report_json(r: &Report) -> String {
    use json::*;
    let mut o = Obj::new();
    o.num("files", r.files as i64);
    o.num("remits", r.remits as i64);
    o.num("claims", r.claims as i64);
    o.num("balance_checks", r.checks as i64);
    o.raw(
        "imbalances",
        &arr(r.imbalances.iter().map(|(f, b)| {
            let mut x = Obj::new();
            x.str("file", f);
            x.str("level", b.level);
            x.str("id", &b.id);
            x.str("expected", &fmt_cents(b.expected));
            x.str("actual", &fmt_cents(b.actual));
            x.end()
        })),
    );
    o.raw(
        "payers",
        &arr(r.payers.iter().map(|p| {
            let mut x = Obj::new();
            x.str("payer", &p.payer);
            x.num("claims", p.claims as i64);
            x.num("denied", p.denied as i64);
            x.str("billed", &fmt_cents(p.billed));
            x.str("paid", &fmt_cents(p.paid));
            x.str("patient_resp", &fmt_cents(p.patient_resp));
            x.str("contractual", &fmt_cents(p.contractual));
            x.str("denied_charges", &fmt_cents(p.denied_charges));
            x.str("underpaid", &fmt_cents(p.underpaid));
            let mut rs: Vec<_> = p.reasons.iter().collect();
            rs.sort_by(|a, b| (b.1).1.cmp(&(a.1).1));
            x.raw(
                "reasons",
                &arr(rs.iter().map(|(k, (n, a))| {
                    let mut y = Obj::new();
                    y.str("code", k);
                    y.str("label", codes::label(k));
                    y.num("count", *n as i64);
                    y.str("amount", &fmt_cents(*a));
                    y.end()
                })),
            );
            x.end()
        })),
    );
    o.raw(
        "findings",
        &arr(r.findings.iter().map(|f| {
            let mut x = Obj::new();
            x.str("kind", f.kind);
            x.str("payer", &f.payer);
            x.str("payer_addr", &f.payer_addr);
            x.str("payer_id", &f.payer_id);
            x.str("payee", &f.payee);
            x.str("payee_npi", &f.payee_npi);
            x.str("claim_id", &f.claim_id);
            x.str("payer_claim_no", &f.payer_claim_no);
            x.str("patient", &f.patient);
            x.str("date", &f.date);
            x.str("proc_code", &f.proc_code);
            x.str("charge", &fmt_cents(f.charge));
            x.str("paid", &fmt_cents(f.paid));
            x.str("at_stake", &fmt_cents(f.at_stake));
            x.raw("carcs", &arr(f.carcs.iter().map(|c| json::quote(c))));
            x.raw("rarcs", &arr(f.rarcs.iter().map(|c| json::quote(c))));
            x.str("category", f.category);
            x.str("label", codes::label(f.carcs.first().map(|s| s.as_str()).unwrap_or("")));
            x.end()
        })),
    );
    o.end()
}

// ---------------------------------------------------------------- wasm ABI

static mut OUT: Vec<u8> = Vec::new();

#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(len);
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

#[no_mangle]
pub unsafe extern "C" fn dealloc(p: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(p, 0, len));
}

/// Input: `edi` = files joined by "\u{1e}" (record separator), each "name\u{1f}content";
/// `fs` = optional fee schedule CSV. Returns JSON length; read it via out_ptr().
#[no_mangle]
pub unsafe extern "C" fn analyze_raw(edi: *const u8, edi_len: usize, fs: *const u8, fs_len: usize) -> usize {
    let e = String::from_utf8_lossy(std::slice::from_raw_parts(edi, edi_len)).into_owned();
    let f = if fs_len > 0 { String::from_utf8_lossy(std::slice::from_raw_parts(fs, fs_len)).into_owned() } else { String::new() };
    let inputs: Vec<(String, String)> = e
        .split('\u{1e}')
        .filter(|s| !s.is_empty())
        .map(|s| match s.split_once('\u{1f}') {
            Some((n, c)) => (n.to_string(), c.to_string()),
            None => ("file".to_string(), s.to_string()),
        })
        .collect();
    let j = report_json(&analyze(&inputs, &f));
    let out = &mut *std::ptr::addr_of_mut!(OUT);
    *out = j.into_bytes();
    out.len()
}

#[no_mangle]
pub unsafe extern "C" fn out_ptr() -> *const u8 {
    (*std::ptr::addr_of!(OUT)).as_ptr()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cents_parse() {
        assert_eq!(cents("186"), Some(18600));
        assert_eq!(cents("-12123.66"), Some(-1212366));
        assert_eq!(cents(".5"), Some(50));
        assert_eq!(cents("1.005"), Some(101));
        assert_eq!(cents("abc"), None);
        assert_eq!(fmt_cents(-1212366), "-12123.66");
    }
    #[test]
    fn denial_fragment() {
        let f = "ST*835*0001~BPR*I*0*C*NON~N1*PR*AETNA~CLP*X1*4*95*0*0*CI*P1~CAS*CO*197*95~SE*5*0001~";
        let rem = parse(f);
        assert_eq!(rem.len(), 1);
        let (_, bad) = balance(&rem[0]);
        assert!(bad.is_empty(), "{:?}", bad);
        let rep = analyze(&[("f".into(), f.into())], "");
        assert_eq!(rep.findings.len(), 1);
        assert_eq!(rep.findings[0].category, "authorization");
    }
    #[test]
    fn imbalance_detected() {
        let f = "ST*835*1~BPR*I*100*C*ACH~N1*PR*P~CLP*A*1*200*90~SVC*HC:99213*200*90~CAS*CO*45*100~SE*6*1~";
        let rem = parse(f);
        let (_, bad) = balance(&rem[0]);
        // service: 200-100=100 != 90; claim: 200-100=100 != 90; txn: 90 != 100
        assert_eq!(bad.len(), 3);
    }
    #[test]
    fn underpayment_vs_fee_schedule() {
        let f = "ST*835*1~BPR*I*60*C*ACH~N1*PR*P~CLP*A*1*200*60*20~SVC*HC:99213*200*60**1~CAS*CO*45*120~CAS*PR*2*20~SE*6*1~";
        let rep = analyze(&[("f".into(), f.into())], "cpt,allowed\n99213,95.00\n");
        assert!(rep.imbalances.is_empty());
        let u: Vec<_> = rep.findings.iter().filter(|f| f.kind == "underpayment").collect();
        assert_eq!(u.len(), 1);
        assert_eq!(u[0].at_stake, 1500); // expected 95 - allowed (60+20)=80
        // payer-specific row overrides the generic row
        let rep = analyze(&[("f".into(), f.into())], "99213,95\nP,99213,80\n");
        assert!(rep.findings.iter().all(|f| f.kind != "underpayment"));
    }
}
