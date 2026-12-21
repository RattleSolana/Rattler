//! Check the compiled program against Rust arithmetic in Solana's VM.
use litesvm::LiteSVM;
use solana_instruction::{AccountMeta, Instruction};
use solana_message::Message;
use solana_signer::Signer;
use solana_transaction::Transaction;

#[test]
fn quotes_round_up_and_require_a_signed_request_with_a_valid_rate() {
    let mut svm = LiteSVM::new().with_mainnet_features();
    let id = harness::address();
    harness::add_program(&mut svm, id);
    let payer = harness::keypair();
    let other = harness::address();
    svm.airdrop(&payer.pubkey(), 10_000_000_000).unwrap();
    svm.airdrop(&other, 1_000_000).unwrap();

    let mut quote = |amount: u64, rate: u64, signed: bool| {
        let mut data = vec![0];
        data.extend_from_slice(&amount.to_le_bytes());
        data.extend_from_slice(&rate.to_le_bytes());
        // A transaction payer always signs. Use a different viewer for
        // the unsigned request so the payer cannot supply its signature.
        let viewer = if signed { payer.pubkey() } else { other };
        let accounts = vec![AccountMeta::new_readonly(viewer, signed)];
        let ix = Instruction {
            program_id: id,
            data,
            accounts,
        };
        svm.expire_blockhash();
        let message = Message::new(&[ix], Some(&payer.pubkey()));
        let tx = Transaction::new(&[&payer], message, svm.latest_blockhash());
        harness::send(&mut svm, tx)
            .map(|m| m.logs)
            .map_err(|e| format!("{:?}", e.err))
    };

    for amount in [0, 1, 2, 9_999, 10_000, 10_001, 1 << 63, u64::MAX] {
        for rate in [0, 1, 25, 5_000, 9_999, 10_000] {
            let logs = quote(amount, rate, true).unwrap();
            let fee = (u128::from(amount) * u128::from(rate)).div_ceil(10_000) as u64;
            let net = amount - fee;
            let expected = format!("Program log: {fee:#x}, {net:#x}, {amount:#x}, {rate:#x}, 0x0");
            assert!(logs.contains(&expected), "{amount}, {rate}: {logs:?}");
        }
    }
    for rate in [10_001, u64::MAX] {
        let error = quote(u64::MAX, rate, true).unwrap_err();
        assert!(error.contains("Custom(6000)"), "{error}");
    }
    let error = quote(1, 1, false).unwrap_err();
    assert!(error.contains("Custom(2002)"), "{error}");
}
