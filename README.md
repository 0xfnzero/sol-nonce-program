# sol-nonce-program

A Pinocchio transaction guard for Solana. Send several signed variants of **one order** with different tips. At most one can commit for a given program, authority, lane and counter on the canonical chain. The guard checks no trade details. Only sign variants you intend to execute.

## Build and verify

Use recent Rust, cargo-build-sbf and platform tools v1.57. The program and host have separate locks for their Solana dependencies.

```sh
cargo build-sbf --tools-version v1.57 --manifest-path program/Cargo.toml
cargo test --locked --all-targets
cargo run --locked --example race
```

[The LiteSVM example](client/examples/race.rs) runs the actual SBF with different recipients and signatures. No RPC or wallet is needed. Deploy your own verified binary with `solana program deploy program/target/deploy/sol_nonce_program.so --url devnet` using a funded devnet wallet. Use the returned program ID. Check cluster support for System Program CreateAccountAllowPrefund. Protect the upgrade authority. No default deployment is assumed.

## Rust client

1. Derive and cache `NonceAccount::new(program_id, authority, lane)`. Submit `initialize()` once in a separate transaction signed and funded by the authority. Initial counter is zero. There is no reset or close instruction. Rent stays locked.
2. Read the PDA and validate with `counter(address, owner, &data)`. Bind that value to the order. Prepend `consume(expected)` to **every** variant before tips and swaps in the same atomic transaction. Use a recent blockhash. Keep the same expected value on retries even after a timeout. Reconcile signatures and state before proceeding.
3. Success increments the counter. A later instruction failure rolls back the increment and same-transaction tips. Stale counters return custom error 1. Executed failures still pay network fees. For independent outstanding orders use separate lanes. Never reuse a pending counter for an unrelated order while old signatures could land.

PDA seeds are `["nonce", authority, lane_u64_le]`. State is 32 authority bytes followed by a little-endian u64. Initialize takes tag 0 plus lane, writable signer, writable PDA and System Program. Consume takes tag 1 plus expected u64 LE, signer and writable PDA. The guard does not extend transaction lifetime or cover separately submitted tips.
