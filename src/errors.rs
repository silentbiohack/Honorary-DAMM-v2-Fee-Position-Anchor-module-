use anchor_lang::prelude::*;

#[error_code]
pub enum StarError {
    #[msg("Base fees detected; quote-only enforcement failed")]
    QuoteOnlyViolation,
    #[msg("Crank gate: must wait 24h between sessions")]
    Gate24h,
    #[msg("Daily cap exceeded")]
    DailyCap,
    #[msg("Invalid pool configuration")]
    InvalidPoolConfig,
    #[msg("Empty page: no investors to pay in this range")]
    EmptyPage,
}
