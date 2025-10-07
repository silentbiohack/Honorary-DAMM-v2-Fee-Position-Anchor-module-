use anchor_lang::prelude::*;

#[event]
pub struct HonoraryPositionInitialized {
    pub pos: Pubkey,
    pub owner: Pubkey,
}

#[event]
pub struct QuoteFeesClaimed {
    pub day_id: u64,
    pub claimed_quote: u64,
}

#[event]
pub struct InvestorPayoutPage {
    pub day_id: u64,
    pub page_from: u32,
    pub page_count: u32,
    pub paid: u64,
    pub carry: u64,
}

#[event]
pub struct CreatorPayoutDayClosed {
    pub day_id: u64,
    pub to_creator: u64,
}
