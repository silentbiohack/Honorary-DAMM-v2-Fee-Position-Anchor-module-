# Star Honorary DAMM v2 Fee Position (Anchor module)

This repository implements an Anchor-compatible program for Star’s Honorary DAMM v2 Fee Position. It creates and manages a quote-only LP fee position owned by a program PDA and provides a permissionless daily crank that distributes fees to investors based on locked allocations, sending the remainder to the creator.

## Recent Changes
- Fixed investor transfers in `crank_page`: consistent use of PDA authority and correct `from`/`to` accounts derived from remaining accounts.
- Strengthened initialization: validated pool token order (`token_a_mint == base`, `token_b_mint == quote`) and ensured `cp_amm_program == cp_amm::id()`.
- Expanded tests: added `QuoteOnlyViolation` case, pagination idempotence, and dust/carry-over below `min_payout_lamports` skeletons and scenarios.
- Updated documentation: clarified CPI accounts, program validations, event semantics, and daily/pagination behavior.

## Architecture
- `InvestorFeePositionOwnerPda`: PDA authority for the honorary LP position. Seeds: `[VAULT_SEED, vault, "investor_fee_pos_owner"]`.
- `PolicyPda` (`Policy`): payout policy containing `admin`, `quote_mint`, `investor_fee_share_bps`, `daily_cap`, `min_payout_lamports`, `y0`.
- `ProgressPda` (`Progress`): daily state containing `last_distribution_ts`, `day_id`, `cumulative_distributed`, `carry_over`, `cursor`, `claimed_today`, `last_treasury_balance`.
- `FeeReportPda` (`FeeReport`): report of `quote_claimed` and `base_claimed` after cp‑amm CPI for quote-only enforcement.
- `ProgramQuoteTreasuryATA`: ATA owned by `InvestorFeePositionOwnerPda` for the `quote_mint` (treasury where quote fees land).
- `CreatorQuoteATA`: recipient of the daily remainder.

## Initialization
Instruction `initialize_honorary_position`:
- Validates `investor_fee_share_bps <= 10000` and `y0 > 0`.
- Validates the pool token order: `token_a_mint` must match the pool’s base mint; `token_b_mint` must match the pool’s quote mint.
- Validates `cp_amm_program == cp_amm::id()`.
- Stores `Policy` and initializes `Progress` and `FeeReport`.
- Derives `InvestorFeePositionOwnerPda` using deterministic seeds.
- Requires existing `ProgramQuoteTreasuryATA` for `quote_mint` (ATA of `InvestorFeePositionOwnerPda`). The program validates mint and owner; it does not auto‑create ATAs.
Event: `HonoraryPositionInitialized { pos, owner }`.

## Daily Crank
Instruction `crank_page` (permissionless):
- 24h gate: opens a new session if `now >= last_distribution_ts + 86400` and resets day counters.
- Claims via cp‑amm using CPI into `ProgramQuoteTreasuryATA`; cp‑amm must update `FeeReport.quote_claimed` and `FeeReport.base_claimed`.
- Quote-only enforcement: fails if `FeeReport.base_claimed != 0`.
- Computes investor share: `eligible_share_bps = min(investor_fee_share_bps, floor(locked_total / y0 * 10000))`.
- Distributes per page using `Streamflow`-provided investor locks via remaining accounts; applies daily cap and `min_payout_lamports`. Amounts below `min_payout_lamports` accumulate as dust in `carry_over`.
- Sends remainder of the day’s distributable quote to `CreatorQuoteATA` and emits `CreatorPayoutDayClosed`.
Events:
- `QuoteFeesClaimed { day_id, claimed_quote }`
- `InvestorPayoutPage { day_id, page_from, page_count, paid, carry }`
- `CreatorPayoutDayClosed { day_id, to_creator }`

## Validation
- Pool and quote mint: `policy_pda.quote_mint` must equal `cp_amm_pool.quote_mint`.
- Treasury ATA: must be the associated token account of `InvestorFeePositionOwnerPda` for `quote_mint`.
- Creator ATA: must be the associated token account of `policy.admin` for `quote_mint`.
- Programs: runtime checks enforce `token_program == spl-token`, `associated_token_program == spl-associated-token`, and `cp_amm_program == cp_amm::id()`.
- 24h gate: attempting to open a new day before `last_distribution_ts + 86400` returns `Gate24h` (pagination within the same day is allowed).
- Streamflow locks: remaining accounts must be ordered pairs `[InvestorLock, Investor TokenAccount]` with `TokenAccount.mint == policy.quote_mint` and `TokenAccount.owner == InvestorLock.owner`.

### Recommended init-time pool validation (official DAMM v2 layout)
If you integrate the official Meteora DAMM v2 layout/IDL at initialization, also verify:
- `policy_pda.quote_mint == pool.quote_mint`.
- `collect_fee_mode == Quote` (LP Fee Collection Mode — Quote token only).
- Token order conforms to the pool’s base/quote ordering.
On mismatch or non‑Quote collection mode, initialization should fail with `InvalidPoolConfig`.

### Quote-only runtime enforcement
During `crank_page`, the program requires `fee_report_pda.base_claimed == 0` after the CPI to cp‑amm. Any non‑zero base fees result in `QuoteOnlyViolation` before payouts.

## Invariants
- 24h gate: open a new session if `now >= last_distribution_ts + 86400`.
- Quote-only: base fees must remain zero.
- Math: all divisions use floor; dust accumulates in `carry_over`.
- Daily cap: restricts total payouts per day.
- Liveness: missing investor ATA is allowed; payouts are skipped or dusted.

## Accounts for `initialize_honorary_position`
- `payer`: signer funding initialization.
- `cp_amm_pool`: pool account.
- `cp_amm_program`: CP‑AMM program account (validated via `cp_amm::id()`; ID `cpamdpZCGKUy5JxQXB4dcpGPiikHawvSWAd6mEn1sGG`).
- `vault`: cp‑amm vault pubkey (seed).
- `investor_fee_position_owner_pda`: PDA derived.
- `policy_pda`: new account.
- `progress_pda`: new account.
- `fee_report_pda`: new account.
- `quote_mint`: SPL mint.
- `program_quote_treasury_ata`: ATA for the PDA.
- `token_program`, `associated_token_program`, `system_program`.

## Accounts for `crank_page`
- `cranker`: any signer.
- `cp_amm_pool`: pool.
- `cp_amm_program`: CP‑AMM program account (validated via `cp_amm::id()`).
- `cp_amm_position`: LP position account.
- `position_nft_account`: PDA’s ATA for the position NFT mint.
- `token_a_vault`, `token_b_vault`: pool vaults.
- `token_a_mint`, `token_b_mint`: pool mints.
- `token_a_program`, `token_b_program`: token programs per side (if metapool/alt programs are used).
- `vault`: seed input.
- `investor_fee_position_owner_pda`: PDA authority.
- `policy_pda`, `progress_pda`, `fee_report_pda`.
- `program_quote_treasury_ata`, `creator_quote_ata`.
- `token_program`, `associated_token_program`, `system_program`.
- `streamflow_program`: Program ID used to validate `StreamflowLock` accounts (configurable constant).
Remaining accounts order:
- Repeating pairs of `[InvestorLock account, Investor TokenAccount]` used to determine locked amounts and payout destinations.
- Each page uses only investor pairs; the program derives the signer PDA and transfers from `ProgramQuoteTreasuryATA` to each investor ATA. Remainder goes to `CreatorQuoteATA`.

## Accounts for CPI `claim_position_fee`
- `owner`: PDA owner of the LP position (`InvestorFeePositionOwnerPda`).
- `pool`: cp‑amm pool.
- `position`: LP position.
- `receiver`: `ProgramQuoteTreasuryATA` (ATA under `InvestorFeePositionOwnerPda` and `quote_mint`).
- `positionNftAccount`: ATA for the position NFT owned by the PDA.
- `tokenAVault`, `tokenBVault`.
- `tokenAMint`, `tokenBMint`.
- `tokenAProgram`, `tokenBProgram`.
- Standard: `token_program`, `associated_token_program`, `system_program`, `cp_amm_program`.

The CPI is invoked using `CpiContext::new_with_signer(cp_amm_program, ClaimPositionFee { ... }, &[&pda_seeds])`. Immediately after the CPI, quote‑only is enforced via `require!(fee_report_pda.base_claimed == 0, QuoteOnlyViolation)`.

## Errors
- `QuoteOnlyViolation`: base fees are present.
- `Gate24h`: 24h gate violation.
- `DailyCap`: daily cap exceeded.
- `InvalidPoolConfig`: invalid pool or token configuration.
- `EmptyPage`: page has no investors.

## Day and Pagination Semantics
- `day_id` increments when a new daily session opens.
- `cursor` tracks the last processed index across investor pages.
- Idempotent pages: re‑cranking an already processed range emits an event with `paid=0`.
- `claimed_today` sums total quote claimed during the day.

## Integration Guide
1. CP‑AMM (Meteora DAMM v2):
- Program ID: `cpamdpZCGKUy5JxQXB4dcpGPiikHawvSWAd6mEn1sGG` (mainnet/devnet).
- CPI instruction: `claim_position_fee` — exact account set described in the section “Accounts for CPI claim_position_fee” (reference: SDK `claimPositionFee2`). The claim transfers quote fees to the PDA’s treasury ATA and updates `FeeReport.quote_claimed` and `FeeReport.base_claimed`.
- References: Meteora DAMM v2 README (Deployments, Endpoints) and examples for “Claim Position Fee”.
2. Streamflow:
- Provide investor locks via remaining accounts as pairs: `[StreamflowLock, Investor TokenAccount]`.
- Validation: `TokenAccount.mint == policy.quote_mint`, `TokenAccount.owner == StreamflowLock.owner`, and optional Streamflow Program ID check (`lock.owner == STREAMFLOW_PROGRAM_ID`, configurable).
3. Usage:
- Call `crank_page { page_from, page_count }` page by page until all investors are processed for the current day.
- Ensure `CreatorQuoteATA` exists; the day’s remainder is transferred there.

## Test Matrix
Current and planned tests (`tests/bankrun.rs`):
- Quote‑only enforcement: simulated cp‑amm claim with `base_claimed > 0` fails with `QuoteOnlyViolation` before any transfers.
- Pagination idempotence: re‑cranking the same page yields `paid=0` with no double‑spend; balances and `cursor` remain unchanged.
- Dust and daily cap: payouts under `min_payout_lamports` accumulate into `carry_over`; daily cap enforced; eventually dust can be paid out once above threshold.
- All unlocked: `locked_total=0` sends all claimed quote to creator.
- 24h gate: attempting to open a new day earlier than 24h yields `Gate24h`.

## Remaining Accounts Order
For `crank_page`, provide repeating pairs `[StreamflowLock, Investor TokenAccount]` in strict order. Each pair is used to compute weight (`locked`) and the payout destination.
Validation per pair:
- `lock.owner == STREAMFLOW_PROGRAM_ID` (optional Program ID validation for Streamflow).
- `investor_ata.mint == policy_pda.quote_mint`.
- `investor_ata.owner == lock.owner`.

## PDA & Seeds
- `InvestorFeePositionOwnerPda`: seeds `[VAULT_SEED, vault, "investor_fee_pos_owner"]`.
- `PolicyPda` (`Policy`): seed `policy_pda`, size `32 + 32 + 2 + 8 + 8 + 8`.
- `ProgressPda` (`Progress`): seed `progress_pda`, size `8 + 8 + 8 + 8 + 4 + 8 + 8`.
- `FeeReportPda` (`FeeReport`): seed `fee_report`, size `8 + 8 + 8`.
- `ProgramQuoteTreasuryATA`: ATA under `InvestorFeePositionOwnerPda` and `quote_mint`.

## Notes
- Uses a local `cp_amm` crate (compatibility stub); program validation checks `cp_amm_program == cp_amm::id()`.
- For production, integrate the official Meteora DAMM v2 crate/IDL and use the real CPI `claim_position_fee` and pool layout validations.

## Problems and Diagnostics
CP‑AMM CPI errors (`require_keys_eq` or invalid accounts):
- Ensure `cp_amm_program == cp_amm::id()`.
- Verify CPI accounts match the section “Accounts for CPI claim_position_fee”.
- Check signer seeds for `InvestorFeePositionOwnerPda`: `[VAULT_SEED, vault, "investor_fee_pos_owner"]` and correct bump.
- Ensure `positionNftAccount` is the PDA’s ATA for the position NFT mint.

`QuoteOnlyViolation` after CPI:
- At initialization (if using official layout), verify `collect_fee_mode == Quote`.
- Use the real DAMM v2 CPI; the local stub should not set `base_claimed > 0`.
- Inspect the persisted `FeeReport.base_claimed`.

Streamflow validation errors:
- Ensure `STREAMFLOW_PROGRAM_ID` matches the deployed Streamflow program ID (if validating).
- For each pair: `investor_ata.mint == policy_pda.quote_mint`, `investor_ata.owner == lock.owner`.
- Strictly follow remaining accounts order: `[StreamflowLock, Investor TokenAccount]`.

24h gate (`Gate24h`):
- A new session opens only when `now >= last_distribution_ts + 86400`.
- For pagination within the same day, reuse current state and adjust `page_from/page_count`.

Idempotent pages (`paid=0`):
- Compare `progress.cursor` with the requested range; skip already processed indices.

Missing `ProgramQuoteTreasuryATA`:
- Create the PDA’s ATA for `quote_mint` before invoking `crank_page`.

Token program mismatch:
- Ensure `token_program == spl-token` and `associated_token_program == spl-associated-token`.

PDA derivation mismatch:
- Re‑derive the PDA using the documented seeds and compare with the account key; verify bump.

Build/tests failing:
- Run `cargo build --release` and fix compilation errors.
- Use `tests/bankrun.rs` and expand coverage based on the “Test Matrix”.

Logs and debugging:
- Track events: `QuoteFeesClaimed`, `InvestorPayoutPage`, `CreatorPayoutDayClosed`.
- Review error codes in `src/errors.rs`.

## Release & CI
- Build: `cargo build --release` must succeed.
- Format: `cargo fmt -- --check` passes with no diffs.
- Lint: `cargo clippy -- -D warnings` passes (warnings denied).
- Tests: `anchor test` or `cargo test` passes across the matrix:
- Quote‑only enforcement (`QuoteOnlyViolation`).
- Pagination idempotence (`paid=0`, balances unchanged, cursor consistent).
- Dust/carry‑over below `min_payout_lamports` and eventual payout when above threshold.
- Daily cap enforcement.
- All unlocked case (remainder to creator).
- 24h gate (`Gate24h`).
- Program/ATA validations.

Example CI step (GitHub Actions):
```
      - name: Build (release)
        run: cargo build --release
      - name: Format check
        run: cargo fmt -- --check
      - name: Clippy (deny warnings)
        run: cargo clippy -- -D warnings
      - name: Tests
        run: cargo test --all --all-features
```

## Integration Examples

Initialization (program setup):
- Create `PolicyPda`, `ProgressPda`, `FeeReportPda`.
- Validate pool token order (`token_a_mint == base`, `token_b_mint == quote`) and `cp_amm_program == cp_amm::id()`.
- Ensure `ProgramQuoteTreasuryATA` exists for `InvestorFeePositionOwnerPda` and `quote_mint`.
- Call `initialize_honorary_position` with accounts and seeds `[VAULT_SEED, vault, "investor_fee_pos_owner"]`.

Daily crank (pagination):
- For each day: call `crank_page { page_from, page_count }` repeatedly until all investors are processed.
- Provide remaining accounts as `[StreamflowLock, Investor TokenAccount]` pairs.
- After CPI claim, enforce `fee_report.base_claimed == 0`.
- Transfer per‑investor payouts if `>= min_payout_lamports`; otherwise accumulate in `carry_over`.
- Close the day and transfer remainder to `CreatorQuoteATA`.

Pseudocode: CPI `claim_position_fee` via PDA signer
```rust
let pda_seeds: &[&[u8]] = &[VAULT_SEED, vault.as_ref(), b"investor_fee_pos_owner", &[pda_bump]];
let signer_seeds: &[&[&[u8]]] = &[pda_seeds];

let cpi_accounts = cp_amm::cpi::accounts::ClaimPositionFee {
    owner: investor_fee_position_owner_pda.to_account_info(),
    pool: cp_amm_pool.to_account_info(),
    position: cp_amm_position.to_account_info(),
    receiver: program_quote_treasury_ata.to_account_info(),
    position_nft_account: position_nft_account.to_account_info(),
    token_a_vault: token_a_vault.to_account_info(),
    token_b_vault: token_b_vault.to_account_info(),
    token_a_mint: token_a_mint.to_account_info(),
    token_b_mint: token_b_mint.to_account_info(),
    token_a_program: token_a_program.to_account_info(),
    token_b_program: token_b_program.to_account_info(),
    token_program: token_program.to_account_info(),
    associated_token_program: associated_token_program.to_account_info(),
    system_program: system_program.to_account_info(),
    cp_amm_program: cp_amm_program.to_account_info(),
};

cp_amm::cpi::claim_position_fee(
    CpiContext::new_with_signer(
        cp_amm_program.to_account_info(),
        cpi_accounts,
        signer_seeds,
    ),
    /* args if any */
)?;

require!(fee_report.base_claimed == 0, QuoteOnlyViolation);
```

Pseudocode: constructing remaining accounts from Streamflow locks
```rust
// remaining: [&AccountInfo]
let mut i = 0;
while i + 1 < remaining.len() {
    let lock_ai = remaining[i];
    let investor_ata_ai = remaining[i + 1];

    // Deserialize and validate
    let investor_ata: anchor_spl::token::TokenAccount = 
        Account::try_from(&investor_ata_ai)?;
    require_keys_eq!(investor_ata.mint, policy.quote_mint);
    // Optionally check Streamflow program/owner linkage here

    // Compute payout based on lock state and eligible_share_bps
    let payout_lamports = compute_payout_for(lock_ai, eligible_share_bps, /* ... */);
    if payout_lamports >= policy.min_payout_lamports {
        // Transfer from ProgramQuoteTreasuryATA to investor_ata
        transfer_quote(
            &investor_fee_position_owner_pda,
            &program_quote_treasury_ata,
            &investor_ata_ai,
            payout_lamports,
            signer_seeds,
        )?;
        paid_sum += payout_lamports;
    } else {
        carry_over += payout_lamports;
    }

    i += 2;
}
emit!(InvestorPayoutPage { day_id, page_from, page_count, paid: paid_sum, carry: carry_over });
```

TypeScript example: invoking `crank_page` via Anchor client
```ts
await program.methods
  .crankPage({ pageFrom: 0, pageCount: 10 })
  .accounts({
    cranker: wallet.publicKey,
    cpAmmPool,
    cpAmmProgram,
    cpAmmPosition,
    positionNftAccount,
    tokenAVault,
    tokenBVault,
    tokenAMint,
    tokenBMint,
    tokenAProgram,
    tokenBProgram,
    vault,
    investorFeePositionOwnerPda,
    policyPda,
    progressPda,
    feeReportPda,
    programQuoteTreasuryAta,
    creatorQuoteAta,
    tokenProgram,
    associatedTokenProgram,
    systemProgram,
    streamflowProgram,
  })
  .remainingAccounts(streamflowPairs /* [lock, investor_ata] repeated */)
  .rpc();
```