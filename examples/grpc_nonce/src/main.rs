use sol_parser_sdk::{
    accounts::{liquidity_snapshot::RawAccountSnapshotEvent, AccountData},
    grpc::{AccountFilter, EventType, EventTypeFilter, YellowstoneGrpc},
    DexEvent,
};
use sol_trade_sdk::{
    trading::{common::build_transaction, MiddlewareManager},
    ProgramNoncePool,
};
use solana_sdk::{
    hash::Hash,
    instruction::Instruction,
    pubkey::Pubkey,
    signature::{Keypair, Signer},
};
use std::{env, sync::Arc, time::Duration};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[tokio::main]
async fn main() -> Result<()> {
    if env::args().nth(1).as_deref() != Some("--live") {
        return demo();
    }
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let program = env::var("PROGRAM_ID")?.parse()?;
    let pool = ProgramNoncePool::new(program, env::var("AUTHORITY")?.parse()?, 2);
    let grpc = YellowstoneGrpc::new(env::var("GRPC_URL")?, env::var("GRPC_TOKEN").ok())?;
    let keys = pool
        .accounts()
        .map(|a| a.address().to_string())
        .collect::<Vec<_>>();
    println!("Waiting for changes on {keys:?}");
    let queue = grpc
        .subscribe_dex_events(
            vec![],
            vec![AccountFilter {
                account: keys,
                owner: vec![],
                filters: vec![],
            }],
            Some(EventTypeFilter::include_only(vec![
                EventType::AccountRawSnapshot,
            ])),
        )
        .await?;
    let mut revision = None;
    loop {
        let event = queue.pop();
        let health = grpc.subscription_status();
        if revision.is_none()
            && health.generation == 1
            && health.dropped_events == 0
            && health.connected
        {
            revision = Some(health.continuity_revision);
        }
        if revision != Some(health.continuity_revision) || !health.connected {
            pool.invalidate();
            revision = if health.generation == 0 {
                None
            } else {
                Some(health.continuity_revision)
            };
            if health.generation != 0 {
                while queue.pop().is_some() {}
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        }
        match event {
            Some(DexEvent::RawAccountSnapshot(s)) => ingest(&pool, program, &s),
            None => tokio::time::sleep(Duration::from_millis(1)).await,
            _ => {}
        }
    }
}

fn ingest(pool: &ProgramNoncePool, program: Pubkey, s: &RawAccountSnapshotEvent) {
    let Some(lane) = pool.accounts().find(|a| a.address() == s.account.pubkey) else {
        return;
    };
    let value = s.program_nonce(&program, &lane.address(), &lane.authority());
    if pool.update(lane.address(), s.metadata.slot, s.write_version, value) {
        println!(
            "slot={} pda={} counter={value:?}",
            s.metadata.slot,
            lane.address()
        );
    }
}

fn demo() -> Result<()> {
    let payer = Arc::new(Keypair::new());
    let authority = payer.pubkey();
    let program = Pubkey::new_unique();
    let pool = ProgramNoncePool::new(program, authority, 2);
    let lane = pool.accounts().next().unwrap();
    let mut data = authority.to_bytes().to_vec();
    data.extend_from_slice(&7u64.to_le_bytes());
    let mut snapshot = RawAccountSnapshotEvent {
        account: AccountData {
            pubkey: lane.address(),
            owner: program,
            lamports: 2_000_000,
            executable: false,
            rent_epoch: 0,
            data,
        },
        metadata: Default::default(),
        write_version: 1,
        is_startup: false,
    };
    snapshot.metadata.slot = 101;
    ingest(&pool, program, &snapshot);
    let order = pool.try_acquire().ok_or("no available lane")?;
    assert_eq!(order.expected(), 7);
    let manager = Arc::new(order.bind(MiddlewareManager::new()));
    let hash = Hash::new_unique();
    let business = [Instruction::new_with_bytes(
        "MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr".parse()?,
        b"demo order",
        vec![],
    )];
    let build = |tip| {
        build_transaction(
            &payer,
            80_000,
            100_000,
            &business,
            &[],
            Some(hash),
            Some(&manager),
            "demo",
            true,
            true,
            &tip,
            0.001,
            None,
        )
    };
    let a = build(Pubkey::new_unique())?;
    let b = build(Pubkey::new_unique())?;
    assert_ne!(a.signatures, b.signatures);
    for tx in [a, b] {
        let ix = &tx.message.instructions()[0];
        let keys = tx.message.static_account_keys();
        assert_eq!(keys[ix.program_id_index as usize], program);
        assert_eq!(keys[ix.accounts[1] as usize], lane.address());
        assert_eq!(ix.data, lane.consume(7).data);
    }
    println!("Signed two variants with the same guard. Nothing broadcast.");
    order.cancel_unlanded();
    Ok(())
}
