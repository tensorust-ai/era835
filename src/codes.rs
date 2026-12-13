//! Plain-English summaries (our own wording) of common Claim Adjustment Reason Codes,
//! grouped into the appeal category that decides which letter applies. Authoritative
//! code text is published by X12 at https://x12.org/codes.

const TABLE: &[(&str, &str, &str)] = &[
    // reason, category, short label
    ("1", "patient_resp", "Deductible"),
    ("2", "patient_resp", "Coinsurance"),
    ("3", "patient_resp", "Copay"),
    ("4", "coding", "Modifier missing or inconsistent with procedure"),
    ("5", "coding", "Procedure code / bill type inconsistent with place of service"),
    ("6", "coding", "Procedure inconsistent with patient age"),
    ("7", "coding", "Procedure inconsistent with patient sex"),
    ("8", "coding", "Procedure inconsistent with provider type/specialty"),
    ("9", "coding", "Diagnosis inconsistent with patient age"),
    ("10", "coding", "Diagnosis inconsistent with patient sex"),
    ("11", "coding", "Diagnosis does not support the procedure"),
    ("15", "authorization", "Authorization number missing or invalid"),
    ("16", "documentation", "Claim lacks information or has billing errors"),
    ("18", "duplicate", "Exact duplicate claim or service"),
    ("19", "cob", "Work-related injury: bill workers' comp carrier"),
    ("20", "cob", "Injury covered by liability carrier"),
    ("22", "cob", "May be covered by another payer (coordination of benefits)"),
    ("23", "cob", "Prior payer adjudication impacts this payment"),
    ("24", "cob", "Covered under a capitation / managed care plan"),
    ("26", "eligibility", "Service before coverage started"),
    ("27", "eligibility", "Service after coverage ended"),
    ("29", "timely_filing", "Filing time limit expired"),
    ("31", "eligibility", "Patient not identified as a member"),
    ("32", "eligibility", "Dependent not eligible"),
    ("33", "eligibility", "Insured has no dependent coverage"),
    ("39", "authorization", "Authorization denied"),
    ("40", "medical_necessity", "Does not meet emergency care criteria"),
    ("45", "contractual", "Charge exceeds fee schedule / contracted amount"),
    ("50", "medical_necessity", "Not deemed medically necessary"),
    ("55", "medical_necessity", "Considered experimental / investigational"),
    ("56", "medical_necessity", "Not proven effective"),
    ("58", "coding", "Invalid place of service"),
    ("59", "bundling", "Multiple / concurrent procedure rules applied"),
    ("94", "other", "Processed in excess of charges"),
    ("96", "non_covered", "Non-covered charge"),
    ("97", "bundling", "Included in payment for another service"),
    ("107", "bundling", "Related or qualifying service not paid"),
    ("109", "cob", "Not covered by this payer: send to correct payer"),
    ("119", "non_covered", "Benefit maximum reached"),
    ("129", "documentation", "Prior processing information incorrect"),
    ("140", "eligibility", "Patient / insured health ID mismatch"),
    ("146", "coding", "Diagnosis invalid for date of service"),
    ("150", "medical_necessity", "Information does not support this level of service"),
    ("151", "medical_necessity", "Information does not support this many services"),
    ("167", "non_covered", "Diagnosis not covered"),
    ("170", "credentialing", "Not paid when performed by this provider type"),
    ("181", "coding", "Procedure code invalid for date of service"),
    ("182", "coding", "Modifier invalid for date of service"),
    ("185", "credentialing", "Rendering provider not eligible for this service"),
    ("197", "authorization", "Precertification / authorization absent"),
    ("198", "authorization", "Precertification / authorization exceeded"),
    ("199", "authorization", "Revenue code and procedure code do not match"),
    ("204", "non_covered", "Not covered under the patient's current benefit plan"),
    ("206", "documentation", "NPI missing"),
    ("208", "credentialing", "NPI does not match"),
    ("222", "medical_necessity", "Exceeds hours / days / units for this provider"),
    ("226", "documentation", "Requested information not provided or insufficient"),
    ("227", "documentation", "Requested information not provided by patient"),
    ("234", "bundling", "Procedure not paid separately"),
    ("236", "bundling", "Procedure or modifier combination not compatible (NCCI)"),
    ("242", "credentialing", "Services not provided by network / primary care provider"),
    ("252", "documentation", "Additional documentation needed"),
    ("253", "contractual", "Sequestration reduction"),
    ("272", "non_covered", "Coverage / program guidelines not met"),
    ("273", "non_covered", "Coverage / program guidelines exceeded"),
    ("276", "other", "Services denied by prior payer not covered by this payer"),
    ("288", "authorization", "Referral absent"),
    ("B7", "credentialing", "Provider not certified for this procedure on this date"),
    ("B9", "cob", "Patient enrolled in hospice"),
    ("B11", "cob", "Transferred to the correct payer/contractor"),
    ("B15", "bundling", "Requires a qualifying service that was not paid"),
    ("B16", "credentialing", "'New patient' qualifications not met"),
    ("N/A", "other", "Other"),
];

fn split(code: &str) -> &str {
    match code.find('-') {
        Some(i) => &code[i + 1..],
        None => code,
    }
}

pub fn category(code: &str) -> &'static str {
    let r = split(code);
    TABLE.iter().find(|t| t.0 == r).map(|t| t.1).unwrap_or("other")
}

pub fn label(code: &str) -> &'static str {
    let r = split(code);
    TABLE.iter().find(|t| t.0 == r).map(|t| t.2).unwrap_or("")
}
