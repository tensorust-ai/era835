# era835

X12 835 (ERA / Health Care Claim Payment/Advice) parser in dependency-free Rust that compiles to WebAssembly.

- **Exact balancing** in integer cents: service (SVC02 − CAS = SVC03), claim (CLP03 − claim CAS − line CAS = CLP04), and transaction (Σ CLP04 − Σ PLB = BPR02).
- **Denial and underpayment scorecard** by payer: denial rate, denied dollars, line-level denials inside paid claims, and allowed-vs-contract gaps from an optional fee schedule (`cpt,allowed` or `payer,cpt,allowed`).
- Handles 5010 and 4010, any delimiters declared in the ISA, line-wrapped files, and bare ST…SE fragments.

Hosted free browser tool, with nothing uploaded: **https://era835.tensorust.com**

```
cargo run --release --bin era835-check -- file1.835 file2.835 [--fee fees.csv] [--json]
cargo build --release --target wasm32-unknown-unknown --lib   # exports alloc/dealloc/analyze_raw/out_ptr
```

Verification: on 23 public sample 835 files from 18 GitHub repos, the Rust checker and an independent Python/Decimal checker (`verify/xcheck.py`) agree on every file. 17 balance. Each of the 6 that don't has a defect in the file itself (missing or duplicated CAS, BPR ≠ claims paid, deliberately invalid test data).

Reason-code labels are our own plain-English summaries. The authoritative CARC/RARC lists are at https://x12.org/codes. MIT licensed.
