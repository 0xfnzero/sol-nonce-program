use litesvm::LiteSVM;
use sol_nonce_client::NonceAccount;
use solana_address::Address;
use solana_keypair::Keypair;
use solana_signer::Signer;
use solana_system_interface::instruction::transfer;
use solana_transaction::Transaction;

fn main() {
    let mut vm = LiteSVM::new();
    let program = Address::new_unique();
    vm.add_program(
        program,
        include_bytes!("../../program/target/deploy/sol_nonce_program.so"),
    )
    .unwrap();
    let user = Keypair::new();
    let key = user.pubkey();
    let other = Keypair::new();
    let nonce = NonceAccount::new(program, key, 0);
    vm.airdrop(&key, 100_000_000).unwrap();
    vm.airdrop(&other.pubkey(), 10_000_000).unwrap();
    let hash = vm.latest_blockhash();
    let tx = |ix: &[_]| Transaction::new_signed_with_payer(ix, Some(&key), &[&user], hash);
    let read = |vm: &LiteSVM| {
        let state = vm.get_account(&nonce.address()).unwrap();
        nonce
            .counter(nonce.address(), state.owner, &state.data)
            .unwrap()
    };
    vm.send_transaction(tx(&[nonce.initialize()])).unwrap();
    assert_eq!(read(&vm), 0);
    let a = Address::new_unique();
    let b = Address::new_unique();
    let guard = nonce.consume(0);
    let mut wrong = guard.clone();
    wrong.accounts[0].pubkey = other.pubkey();
    assert!(vm
        .send_transaction(Transaction::new_signed_with_payer(
            &[wrong],
            Some(&other.pubkey()),
            &[&other],
            hash
        ))
        .is_err());
    let mut unsigned = guard.clone();
    unsigned.accounts[0].is_signer = false;
    assert!(vm
        .send_transaction(Transaction::new_signed_with_payer(
            &[unsigned],
            Some(&other.pubkey()),
            &[&other],
            hash
        ))
        .is_err());
    assert!(vm
        .send_transaction(tx(&[guard.clone(), transfer(&key, &a, 200_000_000)]))
        .is_err());
    assert_eq!(read(&vm), 0);
    let winner = vm
        .send_transaction(tx(&[guard.clone(), transfer(&key, &a, 1_000_000)]))
        .unwrap();
    assert_eq!(read(&vm), 1);
    let before = vm.get_balance(&key).unwrap();
    let loser = vm
        .send_transaction(tx(&[guard, transfer(&key, &b, 1_000_000)]))
        .unwrap_err();
    assert!(
        loser
            .meta
            .logs
            .iter()
            .any(|s| s.contains("custom program error: 0x1")),
        "{loser:?}"
    );
    assert_eq!(vm.get_balance(&a), Some(1_000_000));
    assert_eq!(vm.get_balance(&b).unwrap_or_default(), 0);
    assert_eq!(read(&vm), 1);
    let fee = before - vm.get_balance(&key).unwrap();
    assert!(fee > 0);
    let next = vm.send_transaction(tx(&[nonce.consume(1)])).unwrap();
    assert_eq!(read(&vm), 2);
    println!(
        "winner {} CU, stale {} CU (fee {} lamports), consume alone {} CU",
        winner.compute_units_consumed,
        loser.meta.compute_units_consumed,
        fee,
        next.compute_units_consumed
    );
}

#[test]
fn guarded_transfers() {
    main()
}
