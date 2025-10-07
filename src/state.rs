use anchor_lang::prelude::*;

#[account]
pub struct Policy {
    pub admin: Pubkey,
    pub quote_mint: Pubkey,
    pub investor_fee_share_bps: u16,
    pub daily_cap: u64,
    pub min_payout_lamports: u64,
    pub y0: u64,
}

impl Policy {
    pub const SEED: &'static [u8] = b"policy_pda";
    pub const SIZE: usize = 32 + 32 + 2 + 8 + 8 + 8;
}

#[account]
pub struct Progress {
    pub last_distribution_ts: i64,
    pub day_id: u64,
    pub cumulative_distributed: u64,
    pub carry_over: u64,
    pub cursor: u32,
    pub claimed_today: u64,
    pub last_treasury_balance: u64,
}

impl Progress {
    pub const SEED: &'static [u8] = b"progress_pda";
    pub const SIZE: usize = 8 + 8 + 8 + 8 + 4 + 8 + 8;
}

pub const VAULT_SEED: &[u8] = b"vault";
pub const INVESTOR_FEE_POS_OWNER: &[u8] = b"investor_fee_pos_owner";

#[account]
pub struct InvestorLock {
    pub owner: Pubkey,
    pub locked: u64,
}

impl InvestorLock {
    pub const SIZE: usize = 32 + 8;
}

#[account]
pub struct FeeReport {
    pub day_id: u64,
    pub quote_claimed: u64,
    pub base_claimed: u64,
}

impl FeeReport {
    pub const SEED: &'static [u8] = b"fee_report";
    pub const SIZE: usize = 8 + 8 + 8;
}
