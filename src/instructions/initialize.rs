use anchor_lang::prelude::*;
// no SPL token types imported here

use crate::{errors::*, events::*, InitializeHonoraryPosition, InitializeParams};

pub fn handler(ctx: Context<InitializeHonoraryPosition>, params: InitializeParams) -> Result<()> {
    require!(
        params.investor_fee_share_bps <= 10_000,
        StarError::InvalidPoolConfig
    );
    require!(params.y0 > 0, StarError::InvalidPoolConfig);
    let quote_mint = ctx.accounts.quote_mint.key();

    // Runtime program checks
    require_keys_eq!(
        ctx.accounts.token_program.key(),
        anchor_spl::token::ID,
        StarError::InvalidPoolConfig
    );
    require_keys_eq!(
        ctx.accounts.associated_token_program.key(),
        anchor_spl::associated_token::ID,
        StarError::InvalidPoolConfig
    );

    // Validate CP-AMM pool configuration: ensure pool.quote_mint matches provided quote_mint
    let pool_info = ctx.accounts.cp_amm_pool.to_account_info();
    let data = pool_info.try_borrow_data()?;
    require!(data.len() >= 64, StarError::InvalidPoolConfig);
    let mut base_arr = [0u8; 32];
    base_arr.copy_from_slice(&data[0..32]);
    let pool_base_mint = Pubkey::new_from_array(base_arr);
    let mut quote_arr = [0u8; 32];
    quote_arr.copy_from_slice(&data[32..64]);
    let pool_quote_mint = Pubkey::new_from_array(quote_arr);
    require_keys_eq!(quote_mint, pool_quote_mint, StarError::InvalidPoolConfig);

    // Enforce expected token order for A/B against pool base/quote
    require_keys_eq!(
        ctx.accounts.token_a_mint.key(),
        pool_base_mint,
        StarError::InvalidPoolConfig
    );
    require_keys_eq!(
        ctx.accounts.token_b_mint.key(),
        pool_quote_mint,
        StarError::InvalidPoolConfig
    );

    // Optional base-fee prevention: if pool exposes a config flags u64 after mints,
    // treat bit0 as "base fees enabled" and reject if set.
    if data.len() >= 72 {
        let mut flags_arr = [0u8; 8];
        flags_arr.copy_from_slice(&data[64..72]);
        let flags = u64::from_le_bytes(flags_arr);
        let base_fees_enabled = (flags & 0x1) != 0;
        require!(!base_fees_enabled, StarError::InvalidPoolConfig);
    }

    // Validate treasury ATA coherence: must be quote mint and owned by PDA authority
    require_keys_eq!(
        ctx.accounts.program_quote_treasury_ata.mint,
        quote_mint,
        StarError::InvalidPoolConfig
    );
    require_keys_eq!(
        ctx.accounts.program_quote_treasury_ata.owner,
        ctx.accounts.investor_fee_position_owner_pda.key(),
        StarError::InvalidPoolConfig
    );

    let policy = &mut ctx.accounts.policy_pda;
    policy.admin = ctx.accounts.payer.key();
    policy.quote_mint = quote_mint;
    policy.investor_fee_share_bps = params.investor_fee_share_bps;
    policy.daily_cap = params.daily_cap;
    policy.min_payout_lamports = params.min_payout_lamports;
    policy.y0 = params.y0;

    let progress = &mut ctx.accounts.progress_pda;
    progress.last_distribution_ts = 0;
    progress.day_id = 0;
    progress.cumulative_distributed = 0;
    progress.carry_over = 0;
    progress.cursor = 0;
    progress.claimed_today = 0;
    progress.last_treasury_balance = 0;

    let fee_report = &mut ctx.accounts.fee_report_pda;
    fee_report.day_id = 0;
    fee_report.quote_claimed = 0;
    fee_report.base_claimed = 0;

    emit!(HonoraryPositionInitialized {
        pos: ctx.accounts.cp_amm_pool.key(),
        owner: ctx.accounts.investor_fee_position_owner_pda.key(),
    });

    Ok(())
}