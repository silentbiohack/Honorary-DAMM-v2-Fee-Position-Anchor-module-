use anchor_lang::prelude::*;
// no imports needed currently

// traits are declared here without using crate items
pub trait CpAmm {
    fn claim_quote_fees(_pool: &AccountInfo, _to: &AccountInfo) -> Result<(u64, u64)>;
}

pub trait Streamflow {
    fn list_investors_page(_cursor: u32, _count: u32) -> Result<Vec<(Pubkey, u64)>>;
}