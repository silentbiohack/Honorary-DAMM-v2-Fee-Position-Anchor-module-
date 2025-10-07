#![allow(unexpected_cfgs)]
use anchor_lang::prelude::*;
use anchor_spl::associated_token::AssociatedToken;
use anchor_spl::token::{Token, TokenAccount};
use std::str::FromStr;
use anchor_lang::solana_program::hash::hash;
use anchor_lang::solana_program::instruction::{AccountMeta, Instruction};
use anchor_lang::solana_program::program::{invoke, invoke_signed};

pub mod cpi {
    use super::*;
    pub mod accounts {
        use super::*;
        #[derive(Accounts)]
        pub struct ClaimPositionFee<'info> {
            /// CHECK
            pub owner: UncheckedAccount<'info>,
            /// CHECK
            pub pool: UncheckedAccount<'info>,
            /// CHECK
            pub position: UncheckedAccount<'info>,
            #[account(mut)]
            pub receiver: Account<'info, TokenAccount>,
            /// CHECK
            pub position_nft_account: UncheckedAccount<'info>,
            /// CHECK
            pub token_a_vault: UncheckedAccount<'info>,
            /// CHECK
            pub token_b_vault: UncheckedAccount<'info>,
            /// CHECK
            pub token_a_mint: UncheckedAccount<'info>,
            /// CHECK
            pub token_b_mint: UncheckedAccount<'info>,
            /// CHECK
            pub token_a_program: UncheckedAccount<'info>,
            /// CHECK
            pub token_b_program: UncheckedAccount<'info>,
            pub token_program: Program<'info, Token>,
            pub associated_token_program: Program<'info, AssociatedToken>,
            pub system_program: Program<'info, System>,
        }
    }

    pub fn claim_position_fee<'a, 'b, 'c, 'info>(
        ctx: anchor_lang::context::CpiContext<'a, 'b, 'c, 'info, accounts::ClaimPositionFee<'info>>,
    ) -> Result<()> {
        // Compute Anchor instruction discriminator for "global:claim_position_fee"
        let disc_full = hash(b"global:claim_position_fee");
        let mut data: Vec<u8> = Vec::with_capacity(8);
        data.extend_from_slice(&disc_full.to_bytes()[..8]);

        // Build AccountMeta list following DAMM v2 IDL order
        let accs = &ctx.accounts;
        let metas: Vec<AccountMeta> = vec![
            // owner (authority) — PDA signer via seeds
            if accs.owner.is_writable {
                AccountMeta::new(accs.owner.key(), true)
            } else {
                AccountMeta::new_readonly(accs.owner.key(), true)
            },
            // pool
            if accs.pool.is_writable {
                AccountMeta::new(accs.pool.key(), false)
            } else {
                AccountMeta::new_readonly(accs.pool.key(), false)
            },
            // position
            if accs.position.is_writable {
                AccountMeta::new(accs.position.key(), false)
            } else {
                AccountMeta::new_readonly(accs.position.key(), false)
            },
            // position_nft_account
            if accs.position_nft_account.is_writable {
                AccountMeta::new(accs.position_nft_account.key(), false)
            } else {
                AccountMeta::new_readonly(accs.position_nft_account.key(), false)
            },
            // token_a_vault
            if accs.token_a_vault.is_writable {
                AccountMeta::new(accs.token_a_vault.key(), false)
            } else {
                AccountMeta::new_readonly(accs.token_a_vault.key(), false)
            },
            // token_b_vault
            if accs.token_b_vault.is_writable {
                AccountMeta::new(accs.token_b_vault.key(), false)
            } else {
                AccountMeta::new_readonly(accs.token_b_vault.key(), false)
            },
            // token_a_mint
            if accs.token_a_mint.is_writable {
                AccountMeta::new(accs.token_a_mint.key(), false)
            } else {
                AccountMeta::new_readonly(accs.token_a_mint.key(), false)
            },
            // token_b_mint
            if accs.token_b_mint.is_writable {
                AccountMeta::new(accs.token_b_mint.key(), false)
            } else {
                AccountMeta::new_readonly(accs.token_b_mint.key(), false)
            },
            // receiver (program_quote_treasury_ata)
            AccountMeta::new(accs.receiver.key(), false),
            // token_a_program
            AccountMeta::new_readonly(accs.token_a_program.key(), false),
            // token_b_program
            AccountMeta::new_readonly(accs.token_b_program.key(), false),
            // token_program
            AccountMeta::new_readonly(accs.token_program.key(), false),
            // associated_token_program
            AccountMeta::new_readonly(accs.associated_token_program.key(), false),
            // system_program
            AccountMeta::new_readonly(accs.system_program.key(), false),
        ];

        // Construct instruction for cp-amm program
        let ix = Instruction {
            program_id: super::id(),
            accounts: metas,
            data,
        };

        // Collect AccountInfos in the same order
        let infos: Vec<anchor_lang::prelude::AccountInfo<'info>> = vec![
            accs.owner.to_account_info(),
            accs.pool.to_account_info(),
            accs.position.to_account_info(),
            accs.position_nft_account.to_account_info(),
            accs.token_a_vault.to_account_info(),
            accs.token_b_vault.to_account_info(),
            accs.token_a_mint.to_account_info(),
            accs.token_b_mint.to_account_info(),
            accs.receiver.to_account_info(),
            accs.token_a_program.to_account_info(),
            accs.token_b_program.to_account_info(),
            accs.token_program.to_account_info(),
            accs.associated_token_program.to_account_info(),
            accs.system_program.to_account_info(),
        ];

        // Invoke with signer seeds when provided via CpiContext::new_with_signer
        if ctx.signer_seeds.is_empty() {
            invoke(&ix, &infos)?;
        } else {
            invoke_signed(&ix, &infos, ctx.signer_seeds)?;
        }

        Ok(())
    }
}

pub fn id() -> Pubkey {
    Pubkey::from_str("cpamdpZCGKUy5JxQXB4dcpGPiikHawvSWAd6mEn1sGG").unwrap()
}