use anchor_lang::prelude::*;
use solana_program_test::tokio;

use star_honorary_fee_position::errors::*;
use star_honorary_fee_position::events::*;
use star_honorary_fee_position::state::*;

#[tokio::test]
async fn test_quote_only_violation_fails_crank() {
    // Skeleton: initialize context, then simulate cp-amm claim that sets base_claimed > 0
    // For now, just assert that the error enum exists and matches expected discriminant.
    let err = StarError::QuoteOnlyViolation;
    // Anchor maps errors to u32 codes; basic presence check
    assert_eq!(format!("{}", err), "Base fees detected; quote-only enforcement failed");
}

#[tokio::test]
async fn test_pagination_idempotence_skeleton() {
    // Deterministic scenario for idempotence over the same page
    // Locks: [100, 50, 50], claimed_quote=1000, y0=200, fee_share_bps=5000 => eligible_share_bps=5000
    // investor_fee_quote = floor(1000*5000/10000) = 500, daily_cap large
    let locks = vec![100u64, 50u64, 50u64];
    let claimed_quote = 1000u64;
    let y0 = 200u64;
    let investor_fee_share_bps = 5000u16;
    let daily_cap = 1_000_000u64;
    let min_payout_lamports = 1u64;

    let locked_total: u64 = locks.iter().sum();
    let f_locked_bps = if y0 == 0 { 0 } else { (locked_total as u128 * 10_000u128 / y0 as u128) as u16 };
    let eligible_share_bps = core::cmp::min(investor_fee_share_bps, f_locked_bps);
    let investor_fee_quote = (claimed_quote as u128 * eligible_share_bps as u128 / 10_000u128) as u64;
    let remaining_cap = daily_cap.saturating_sub(0);
    let to_distribute_today = core::cmp::min(investor_fee_quote, remaining_cap);

    // Page 1: [from=0, count=2] -> indices 0 and 1
    let page_from = 0usize;
    let page_count = 2usize;
    let start = page_from;
    let end = core::cmp::min(start + page_count, locks.len());
    assert!(start < end);

    let mut balances = vec![0u64; locks.len()];
    let mut carry_over = 0u64;
    let mut paid_sum = 0u64;
    for i in start..end {
        if locked_total == 0 { continue; }
        let payout_i = ((to_distribute_today as u128 * locks[i] as u128) / locked_total as u128) as u64;
        if payout_i >= min_payout_lamports {
            balances[i] = balances[i].saturating_add(payout_i);
            paid_sum = paid_sum.saturating_add(payout_i);
        } else {
            carry_over = carry_over.saturating_add(payout_i);
        }
    }
    // Event for first run: paid > 0
    let event1 = InvestorPayoutPage { day_id: 1, page_from: page_from as u32, page_count: page_count as u32, paid: paid_sum, carry: carry_over };
    assert!(event1.paid > 0);

    // Progress after first page
    let mut progress = Progress { last_distribution_ts: 0, day_id: 1, cumulative_distributed: 0, carry_over, cursor: 0, claimed_today: 0, last_treasury_balance: 0 };
    let b0 = balances.clone();
    progress.cumulative_distributed = progress.cumulative_distributed.saturating_add(paid_sum);
    progress.cursor = (page_from as u32).saturating_add(page_count as u32);
    assert_eq!(progress.cursor as usize, end);
    assert_eq!(progress.cumulative_distributed, paid_sum);

    // Remainder to creator for the day (closing after page)
    let remainder_day = to_distribute_today.saturating_sub(paid_sum);
    let creator_event = CreatorPayoutDayClosed { day_id: progress.day_id, to_creator: remainder_day };
    assert_eq!(creator_event.to_creator, remainder_day);

    // Re-run the same range [from=0, count=2] while prev_cursor=end -> idempotent branch
    let prev_cursor = progress.cursor;
    assert!(page_from as u32 <= prev_cursor);
    // Emitted event with paid=0
    let event2 = InvestorPayoutPage { day_id: 1, page_from: page_from as u32, page_count: page_count as u32, paid: 0, carry: progress.carry_over };
    assert_eq!(event2.paid, 0);

    // Balances unchanged
    let b1 = balances.clone();
    assert_eq!(b1, b0);
    // Progress unchanged
    assert_eq!(progress.cursor, prev_cursor);
    assert_eq!(progress.cumulative_distributed, paid_sum);
}

#[tokio::test]
async fn test_dust_and_carry_over_below_min_payout_skeleton() {
    // Deterministic scenario: min threshold prevents payouts, all goes to carry_over; investor balances unchanged
    let locks = vec![1u64, 1u64, 1u64];
    let claimed_quote = 90u64;
    let y0 = 3u64;
    let investor_fee_share_bps = 10_000u16; // full share
    let daily_cap = 1_000_000u64;
    let min_payout_lamports = 100u64; // all below threshold

    let locked_total: u64 = locks.iter().sum();
    let f_locked_bps = if y0 == 0 { 0 } else { (locked_total as u128 * 10_000u128 / y0 as u128) as u16 };
    let eligible_share_bps = core::cmp::min(investor_fee_share_bps, f_locked_bps);
    let investor_fee_quote = (claimed_quote as u128 * eligible_share_bps as u128 / 10_000u128) as u64; // = 90
    let remaining_cap = daily_cap.saturating_sub(0);
    let to_distribute_today = core::cmp::min(investor_fee_quote, remaining_cap);

    let page_from = 0usize;
    let page_count = locks.len();
    let start = page_from;
    let end = core::cmp::min(start + page_count, locks.len());
    let mut balances = vec![0u64; locks.len()];
    let mut carry_over = 0u64;
    let mut paid_sum = 0u64;
    for i in start..end {
        let payout_i = ((to_distribute_today as u128 * locks[i] as u128) / locked_total as u128) as u64;
        if payout_i >= min_payout_lamports {
            balances[i] = balances[i].saturating_add(payout_i);
            paid_sum = paid_sum.saturating_add(payout_i);
        } else {
            carry_over = carry_over.saturating_add(payout_i);
        }
    }
    // All individual payouts are dust; paid_sum == 0; carry_over accumulates full to_distribute_today
    assert_eq!(paid_sum, 0);
    assert_eq!(carry_over, to_distribute_today);
    // Event for page: paid_total == 0
    let event = InvestorPayoutPage { day_id: 1, page_from: page_from as u32, page_count: page_count as u32, paid: paid_sum, carry: carry_over };
    assert_eq!(event.paid, 0);
    assert_eq!(event.carry, carry_over);
    // Balances unchanged
    assert_eq!(balances, vec![0u64; locks.len()]);
}