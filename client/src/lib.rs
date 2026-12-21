//! Rust client for the Solana transaction guard.
use solana_address::Address;
use solana_instruction::{AccountMeta, Instruction};

#[derive(Clone, Copy, Debug)]
pub struct NonceAccount {
    program: Address,
    authority: Address,
    lane: u64,
    address: Address,
}

impl NonceAccount {
    pub fn new(program: Address, authority: Address, lane: u64) -> Self {
        let address = Address::find_program_address(
            &[b"nonce", authority.as_ref(), &lane.to_le_bytes()],
            &program,
        )
        .0;
        Self {
            program,
            authority,
            lane,
            address,
        }
    }
    pub fn address(&self) -> Address {
        self.address
    }
    pub fn authority(&self) -> Address {
        self.authority
    }

    /// Validate the account returned by RPC before caching its counter.
    pub fn counter(&self, address: Address, owner: Address, data: &[u8]) -> Option<u64> {
        if address != self.address
            || owner != self.program
            || data.len() != 40
            || &data[..32] != self.authority.as_ref()
        {
            return None;
        }
        Some(u64::from_le_bytes(data[32..].try_into().ok()?))
    }
    pub fn initialize(&self) -> Instruction {
        self.instruction(
            0,
            self.lane,
            vec![
                AccountMeta::new(self.authority, true),
                AccountMeta::new(self.address, false),
                AccountMeta::new_readonly(Address::default(), false),
            ],
        )
    }
    pub fn consume(&self, expected: u64) -> Instruction {
        self.instruction(
            1,
            expected,
            vec![
                AccountMeta::new_readonly(self.authority, true),
                AccountMeta::new(self.address, false),
            ],
        )
    }
    fn instruction(&self, tag: u8, value: u64, accounts: Vec<AccountMeta>) -> Instruction {
        let mut data = Vec::with_capacity(9);
        data.push(tag);
        data.extend_from_slice(&value.to_le_bytes());
        Instruction {
            program_id: self.program,
            accounts,
            data,
        }
    }
}
