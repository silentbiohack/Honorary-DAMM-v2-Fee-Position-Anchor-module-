#![allow(unexpected_cfgs)]
use anchor_lang::prelude::*;
use anchor_lang::AccountDeserialize;
use anchor_lang::solana_program::program_pack::Pack;
use anchor_spl::associated_token::AssociatedToken;
use anchor_spl::token::spl_token;
use anchor_spl::token::{self, Mint, Token, TokenAccount};
use std::str::FromStr;

pub mod errors;
pub mod events;
pub mod instructions;
pub mod state;

use crate::{errors::*, events::*, state::*};
use cp_amm;
pub fn expected_cp_amm_id() -> Pubkey {
    // Use external cp_amm crate id() for consistency
    cp_amm::id()
}

pub fn streamflow_program_id() -> Pubkey {
    // Default to Streamflow mainnet; can be overridden per network in README/config
    Pubkey::from_str("2ZbvaAxdYcS4tY9zqZQ7Qwc3W3qQ1E1BqgR8u5Stream").unwrap_or(Pubkey::default())
}

declare_id!("Fg6PaFpoGXkYsidMpWxqSWYJjyaoX7xgwKW4JogewVYb");

#[program]
pub mod star_honorary_fee_position {
    use super::*;

    pub fn initialize_honorary_position(
        ctx: Context<InitializeHonoraryPosition>,
        params: InitializeParams,
    ) -> Result<()> {
        instructions::initialize::handler(ctx, params)
    }

    pub fn crank_page(ctx: Context<CrankPage>, params: CrankParams) -> Result<()> {
        let now_ts = Clock::get()?.unix_timestamp;

        // Program ID validation
        require_keys_eq!(
            ctx.accounts.token_program.key(),
            token::ID,
            StarError::InvalidPoolConfig
        );
        require_keys_eq!(
            ctx.accounts.associated_token_program.key(),
            anchor_spl::associated_token::ID,
            StarError::InvalidPoolConfig
        );
        // CP-AMM program must match expected ID
        require_keys_eq!(
            ctx.accounts.cp_amm_program.key(),
            expected_cp_amm_id(),
            StarError::InvalidPoolConfig
        );

        // Creator ATA must be quote mint and owned by policy admin
        require_keys_eq!(
            ctx.accounts.creator_quote_ata.mint,
            ctx.accounts.policy_pda.quote_mint,
            StarError::InvalidPoolConfig
        );
        require_keys_eq!(
            ctx.accounts.creator_quote_ata.owner,
            ctx.accounts.policy_pda.admin,
            StarError::InvalidPoolConfig
        );

        // 24h gate; allow pagination within same day
        {
            let progress = &mut ctx.accounts.progress_pda;
            if progress.last_distribution_ts > 0
                && now_ts < progress.last_distribution_ts + 86_400
                && params.page_from == 0
            {
                return err!(StarError::Gate24h);
            }
            // Open new day if 24h passed
            if now_ts >= progress.last_distribution_ts + 86_400 {
                progress.day_id = progress.day_id.checked_add(1).ok_or(StarError::DailyCap)?;
                progress.last_distribution_ts = now_ts;
                progress.carry_over = 0;
                progress.cumulative_distributed = 0;
                progress.cursor = 0;
                progress.claimed_today = 0;
            }
        }

        // Resolve CPI AccountInfos from remaining to unify lifetimes
        let owner_key = ctx.accounts.investor_fee_position_owner_pda.key();
        let treasury_key = ctx.accounts.program_quote_treasury_ata.key();
        let token_prog_key = ctx.accounts.token_program.key();
        let mut owner_ai: Option<AccountInfo> = None;
        let mut treasury_ai: Option<AccountInfo> = None;
        let mut token_prog_ai: Option<AccountInfo> = None;
        for ai in ctx.remaining_accounts.iter() {
            let k = ai.key();
            if k == owner_key {
                owner_ai = Some(ai.clone());
            }
            if k == treasury_key {
                treasury_ai = Some(ai.clone());
            }
            if k == token_prog_key {
                token_prog_ai = Some(ai.clone());
            }
        }
        let owner_ai = owner_ai.ok_or(error!(StarError::InvalidPoolConfig))?;
        let treasury_ai = treasury_ai.ok_or(error!(StarError::InvalidPoolConfig))?;
        let token_prog_ai = token_prog_ai.ok_or(error!(StarError::InvalidPoolConfig))?;

        // Validate CP-AMM program id
        require_keys_eq!(ctx.accounts.cp_amm_program.key(), cp_amm::id(), StarError::InvalidPoolConfig);

        // CPI to CP-AMM to claim fees; CP-AMM updates FeeReport and Progress
        {
            // PDA signer seeds for InvestorFeePositionOwnerPda
            let vault_key = ctx.accounts.vault.key();
            let (_pda, bump) = Pubkey::find_program_address(
                &[VAULT_SEED, vault_key.as_ref(), INVESTOR_FEE_POS_OWNER],
                &crate::ID,
            );
            let bump_arr = [bump];
            let signer_seeds: &[&[u8]] = &[
                VAULT_SEED,
                vault_key.as_ref(),
                INVESTOR_FEE_POS_OWNER,
                &bump_arr,
            ];
            let signer: &[&[&[u8]]] = &[signer_seeds];
            let cpi_accounts = cp_amm::cpi::accounts::ClaimPositionFee {
                owner: ctx.accounts.investor_fee_position_owner_pda.clone(),
                pool: ctx.accounts.cp_amm_pool.clone(),
                position: ctx.accounts.cp_amm_position.clone(),
                receiver: ctx.accounts.program_quote_treasury_ata.clone(),
                position_nft_account: ctx.accounts.position_nft_account.clone(),
                token_a_vault: ctx.accounts.token_a_vault.clone(),
                token_b_vault: ctx.accounts.token_b_vault.clone(),
                token_a_mint: ctx.accounts.token_a_mint.clone(),
                token_b_mint: ctx.accounts.token_b_mint.clone(),
                token_a_program: ctx.accounts.token_a_program.clone(),
                token_b_program: ctx.accounts.token_b_program.clone(),
                token_program: ctx.accounts.token_program.clone(),
                associated_token_program: ctx.accounts.associated_token_program.clone(),
                system_program: ctx.accounts.system_program.clone(),
            };
            let cpi_ctx = CpiContext::new_with_signer(
                ctx.accounts.cp_amm_program.to_account_info(),
                cpi_accounts,
                signer,
            );
            cp_amm::cpi::claim_position_fee(cpi_ctx)?;

            // Enforce quote-only: base fees must not be claimed
            require!(
                ctx.accounts.fee_report_pda.base_claimed == 0,
                StarError::QuoteOnlyViolation
            );
        }

        // Claimed fees are reported by cp-amm in fee_report_pda
        let claimed_quote: u64 = ctx.accounts.fee_report_pda.quote_claimed;
        emit!(QuoteFeesClaimed {
            day_id: ctx.accounts.progress_pda.day_id,
            claimed_quote,
        });
        let claimed_base: u64 = ctx.accounts.fee_report_pda.base_claimed;
        require!(claimed_base == 0, StarError::QuoteOnlyViolation);
        let day_id_now = ctx.accounts.progress_pda.day_id;
        emit!(QuoteFeesClaimed {
            day_id: day_id_now,
            claimed_quote
        });

        // Build investor list from remaining accounts using Anchor deserialization
        let rem_len = ctx.remaining_accounts.len();
        require!(rem_len >= 2, StarError::EmptyPage);
        let mut investor_pairs: Vec<(usize, u64)> = Vec::new();
        let mut i = 0usize;
        while i + 1 < rem_len {
            // First: InvestorLock account
            let lock_ai = ctx
                .remaining_accounts
                .get(i)
                .cloned()
                .ok_or(error!(StarError::InvalidPoolConfig))?;
            // Ensure lock account is owned by the passed Streamflow program
            require_keys_eq!(
                *lock_ai.owner,
                ctx.accounts.streamflow_program.key(),
                StarError::InvalidPoolConfig
            );
            // Optionally enforce configured Streamflow Program ID if provided
            let sf_expected = streamflow_program_id();
            if sf_expected != Pubkey::default() {
                require_keys_eq!(
                    ctx.accounts.streamflow_program.key(),
                    sf_expected,
                    StarError::InvalidPoolConfig
                );
            }
            let data_lock = lock_ai.try_borrow_data()?;
            let mut slice: &[u8] = &data_lock;
            let lock_acc: InvestorLock = AccountDeserialize::try_deserialize(&mut slice)?;
            // Second: Investor token ATA
            let token_ai = ctx
                .remaining_accounts
                .get(i + 1)
                .cloned()
                .ok_or(error!(StarError::InvalidPoolConfig))?;
            let token_state = spl_token::state::Account::unpack(&token_ai.try_borrow_data()?)?;
            require_keys_eq!(
                token_state.mint,
                ctx.accounts.policy_pda.quote_mint,
                StarError::InvalidPoolConfig
            );
            require_keys_eq!(token_state.owner, lock_acc.owner, StarError::InvalidPoolConfig);

            investor_pairs.push((i + 1, lock_acc.locked));
            i += 2;
        }

        let locked_total: u64 = investor_pairs.iter().map(|(_, l)| *l).sum();
        let y0 = ctx.accounts.policy_pda.y0;
        let f_locked_bps = if y0 == 0 {
            0
        } else {
            (locked_total as u128 * 10_000u128 / y0 as u128) as u16
        };
        let eligible_share_bps =
            core::cmp::min(ctx.accounts.policy_pda.investor_fee_share_bps, f_locked_bps);
        let investor_fee_quote =
            (claimed_quote as u128 * eligible_share_bps as u128 / 10_000u128) as u64;

        let remaining_cap = ctx
            .accounts
            .policy_pda
            .daily_cap
            .saturating_sub(ctx.accounts.progress_pda.cumulative_distributed);
        let to_distribute_today = core::cmp::min(investor_fee_quote, remaining_cap);

        let page_count = params.page_count;
        require!(page_count > 0, StarError::EmptyPage);

        let start = params.page_from as usize;
        let end = core::cmp::min(start + page_count as usize, investor_pairs.len());
        require!(start < end, StarError::EmptyPage);
        let page_investors = &investor_pairs[start..end];

        let prev_cursor = ctx.accounts.progress_pda.cursor;
        let mut carry_over = ctx.accounts.progress_pda.carry_over;
        if params.page_from < prev_cursor {
            emit!(InvestorPayoutPage {
                day_id: day_id_now,
                page_from: params.page_from,
                page_count: params.page_count,
                paid: 0,
                carry: carry_over
            });
            return Ok(());
        }

        let mut paid_sum: u64 = 0;
        for (token_idx, locked_i) in page_investors.iter() {
            if locked_total == 0 {
                continue;
            }
            let weight_num = *locked_i as u128;
            let weight_den = locked_total as u128;
            let payout_i = ((to_distribute_today as u128 * weight_num) / weight_den) as u64;
            if payout_i >= ctx.accounts.policy_pda.min_payout_lamports {
                let vault_key = ctx.accounts.vault.key();
                let (_pda, bump) = Pubkey::find_program_address(
                    &[VAULT_SEED, vault_key.as_ref(), INVESTOR_FEE_POS_OWNER],
                    &crate::ID,
                );
                let bump_arr = [bump];
                let signer_seeds: &[&[u8]] = &[
                    VAULT_SEED,
                    vault_key.as_ref(),
                    INVESTOR_FEE_POS_OWNER,
                    &bump_arr,
                ];
                let signer: &[&[&[u8]]] = &[signer_seeds];
                let investor_ata_ai = &ctx.remaining_accounts[*token_idx];
                let cpi_accounts = token::Transfer {
                    from: treasury_ai.clone(),
                    to: investor_ata_ai.clone(),
                    authority: owner_ai.clone(),
                };
                token::transfer(
                    CpiContext::new_with_signer(token_prog_ai.clone(), cpi_accounts, signer),
                    payout_i,
                )?;
                paid_sum = paid_sum.saturating_add(payout_i);
            } else {
                carry_over = carry_over.saturating_add(payout_i);
            }
        }

        {
            let progress = &mut ctx.accounts.progress_pda;
            progress.cumulative_distributed =
                progress.cumulative_distributed.saturating_add(paid_sum);
            progress.claimed_today = progress.claimed_today.saturating_add(claimed_quote);
            progress.last_treasury_balance = ctx.accounts.program_quote_treasury_ata.amount;
            progress.cursor = params.page_from.saturating_add(params.page_count);
            progress.carry_over = carry_over;
        }

        emit!(InvestorPayoutPage {
            day_id: day_id_now,
            page_from: params.page_from,
            page_count: params.page_count,
            paid: paid_sum,
            carry: carry_over
        });

        let remainder_day = to_distribute_today.saturating_sub(paid_sum);
        if remainder_day > 0 {
            let vault_key = ctx.accounts.vault.key();
            let (_pda, bump) = Pubkey::find_program_address(
                &[VAULT_SEED, vault_key.as_ref(), INVESTOR_FEE_POS_OWNER],
                &crate::ID,
            );
            let bump_arr = [bump];
            let signer_seeds: &[&[u8]] = &[
                VAULT_SEED,
                vault_key.as_ref(),
                INVESTOR_FEE_POS_OWNER,
                &bump_arr,
            ];
            let signer: &[&[&[u8]]] = &[signer_seeds];
            let cpi_accounts = token::Transfer {
                from: ctx.accounts.program_quote_treasury_ata.to_account_info(),
                to: ctx.accounts.creator_quote_ata.to_account_info(),
                authority: ctx
                    .accounts
                    .investor_fee_position_owner_pda
                    .to_account_info(),
            };
            token::transfer(
                CpiContext::new_with_signer(
                    ctx.accounts.token_program.to_account_info(),
                    cpi_accounts,
                    signer,
                ),
                remainder_day,
            )?;
            emit!(CreatorPayoutDayClosed {
                day_id: day_id_now,
                to_creator: remainder_day
            });
        }

        Ok(())
    }

    #[derive(Accounts)]
    pub struct InitializeHonoraryPosition<'info> {
        #[account(mut)]
        pub payer: Signer<'info>,
        pub cp_amm_pool: UncheckedAccount<'info>,
        /// CHECK: CP-AMM position account
        pub cp_amm_position: UncheckedAccount<'info>,
        pub vault: UncheckedAccount<'info>,
        #[account(mut, seeds = [state::VAULT_SEED, vault.key().as_ref(), state::INVESTOR_FEE_POS_OWNER], bump)]
        pub investor_fee_position_owner_pda: UncheckedAccount<'info>,
        #[account(init, payer = payer, space = 8 + state::Policy::SIZE, seeds = [state::Policy::SEED, cp_amm_pool.key().as_ref()], bump)]
        pub policy_pda: Account<'info, state::Policy>,
        #[account(init, payer = payer, space = 8 + state::Progress::SIZE, seeds = [state::Progress::SEED, cp_amm_pool.key().as_ref()], bump)]
        pub progress_pda: Account<'info, state::Progress>,
        #[account(init, payer = payer, space = 8 + state::FeeReport::SIZE, seeds = [state::FeeReport::SEED, progress_pda.key().as_ref()], bump)]
        pub fee_report_pda: Account<'info, state::FeeReport>,
        pub quote_mint: Account<'info, Mint>,
        #[account(mut)]
        pub program_quote_treasury_ata: Account<'info, TokenAccount>,
        /// CHECK: Position NFT ATA owned by PDA
        pub position_nft_account: UncheckedAccount<'info>,
        /// CHECK: token A/B vaults & mints & token program ids
        pub token_a_vault: UncheckedAccount<'info>,
        pub token_b_vault: UncheckedAccount<'info>,
        pub token_a_mint: UncheckedAccount<'info>,
        pub token_b_mint: UncheckedAccount<'info>,
        /// CHECK: token program ids for A/B
        pub token_a_program: UncheckedAccount<'info>,
        pub token_b_program: UncheckedAccount<'info>,

        pub token_program: Program<'info, Token>,
        pub associated_token_program: Program<'info, AssociatedToken>,
        pub system_program: Program<'info, System>,
    }
}

#[derive(Accounts)]
pub struct CrankPage<'info> {
    #[account(mut)]
    pub cranker: Signer<'info>,
    pub cp_amm_pool: UncheckedAccount<'info>,
    /// CHECK: CP-AMM position account
    pub cp_amm_position: UncheckedAccount<'info>,
    pub vault: UncheckedAccount<'info>,
    #[account(mut, seeds = [state::VAULT_SEED, vault.key().as_ref(), state::INVESTOR_FEE_POS_OWNER], bump)]
    pub investor_fee_position_owner_pda: UncheckedAccount<'info>,
    #[account(mut, seeds = [state::Policy::SEED, cp_amm_pool.key().as_ref()], bump)]
    pub policy_pda: Account<'info, state::Policy>,
    #[account(mut, seeds = [state::Progress::SEED, cp_amm_pool.key().as_ref()], bump)]
    pub progress_pda: Account<'info, state::Progress>,
    #[account(mut, associated_token::mint = policy_pda.quote_mint, associated_token::authority = investor_fee_position_owner_pda)]
    pub program_quote_treasury_ata: Account<'info, TokenAccount>,
    #[account(mut, associated_token::mint = policy_pda.quote_mint, associated_token::authority = policy_pda.admin)]
    pub creator_quote_ata: Account<'info, TokenAccount>,
    #[account(mut, seeds = [state::FeeReport::SEED, progress_pda.key().as_ref()], bump)]
    pub fee_report_pda: Account<'info, state::FeeReport>,

    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
    /// CHECK: CP-AMM program
    pub cp_amm_program: UncheckedAccount<'info>,
    /// CHECK: Streamflow program (configurable)
    pub streamflow_program: UncheckedAccount<'info>,
    /// CHECK: Position NFT ATA owned by PDA
    pub position_nft_account: UncheckedAccount<'info>,
    /// CHECK: token A/B vaults & mints & token program ids
    pub token_a_vault: UncheckedAccount<'info>,
    pub token_b_vault: UncheckedAccount<'info>,
    pub token_a_mint: UncheckedAccount<'info>,
    pub token_b_mint: UncheckedAccount<'info>,
    /// CHECK: token program ids for A/B
    pub token_a_program: UncheckedAccount<'info>,
    pub token_b_program: UncheckedAccount<'info>,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Default)]
pub struct InitializeParams {
    pub investor_fee_share_bps: u16,
    pub daily_cap: u64,
    pub min_payout_lamports: u64,
    pub y0: u64,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Default)]
pub struct CrankParams {
    pub page_from: u32,
    pub page_count: u32,
}

// Previous helper `crank_page_impl` was inlined into `crank_page` to resolve lifetime issues and is removed.