#![no_std]
use pinocchio::{
    cpi::{Seed, Signer},
    error::ProgramError as E,
    AccountView, Address, ProgramResult,
};
use pinocchio_system::instructions::CreateAccountAllowPrefund;
pinocchio::program_entrypoint!(process);
pinocchio::no_allocator!();
pinocchio::nostd_panic_handler!();

fn process(id: &Address, accounts: &mut [AccountView], data: &[u8]) -> ProgramResult {
    let [authority, state, rest @ ..] = accounts else {
        return Err(E::NotEnoughAccountKeys);
    };
    if !authority.is_signer() {
        return Err(E::MissingRequiredSignature);
    }
    if !state.is_writable() {
        return Err(E::InvalidAccountData);
    }
    match (data, rest) {
        ([0, lane @ ..], [system]) if lane.len() == 8 => {
            if system.address() != &pinocchio_system::ID {
                return Err(E::IncorrectProgramId);
            }
            let (key, bump) =
                Address::find_program_address(&[b"nonce", authority.address().as_ref(), lane], id);
            if state.address() != &key {
                return Err(E::InvalidSeeds);
            }
            if !state.owned_by(&pinocchio_system::ID) || state.data_len() != 0 {
                return Err(E::AccountAlreadyInitialized);
            }
            let bump = [bump];
            let seeds = [
                Seed::from(b"nonce".as_slice()),
                Seed::from(authority.address().as_ref()),
                Seed::from(lane),
                Seed::from(&bump[..]),
            ];
            CreateAccountAllowPrefund::with_minimum_balance(authority, state, 40, id, None)?
                .invoke_signed(&[Signer::from(&seeds[..])])?;
            state.try_borrow_mut()?[..32].copy_from_slice(authority.address().as_ref());
        }
        ([1, expected @ ..], []) if expected.len() == 8 => {
            // Only initialization can create a program-owned record.
            if !state.owned_by(id) {
                return Err(E::IllegalOwner);
            }
            let mut record = state.try_borrow_mut()?;
            if record.len() != 40 {
                return Err(E::InvalidAccountData);
            }
            if &record[..32] != authority.address().as_ref() {
                return Err(E::IncorrectAuthority);
            }
            let counter = &mut record[32..];
            if counter != expected {
                return Err(E::Custom(1));
            }
            let current =
                u64::from_le_bytes(expected.try_into().map_err(|_| E::InvalidInstructionData)?);
            counter.copy_from_slice(
                &current
                    .checked_add(1)
                    .ok_or(E::ArithmeticOverflow)?
                    .to_le_bytes(),
            );
        }
        _ => return Err(E::InvalidInstructionData),
    }
    Ok(())
}
