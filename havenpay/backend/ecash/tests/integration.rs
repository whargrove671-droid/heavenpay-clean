//! Integration test for havenpay-ecash MintService.

use std::sync::Arc;
use havenpay_ecash::{
    crypto::{blind_message, point_from_hex, point_to_hex, unblind_signature, verify_proof},
    domain::{BlindedMessage, MintKeyset, Proof},
    repository::{MockQuoteRepository, MockSpentSecretRepository},
    service::MintService,
};
use havenpay_payments::provider::MockLightningProvider;
use k256::Scalar;
use k256::elliptic_curve::rand_core::OsRng;
use k256::elliptic_curve::Field;

#[tokio::test]
async fn test_full_mint_and_swap_lifecycle() {
    let mut rng = OsRng;

    // 1. Initialize MintKeyset with seed & denominations
    let seed = b"test_master_seed_00000000000000000000000000000000000000000";
    let denoms = vec![1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096];
    let mint_keyset = MintKeyset::derive_from_seed(seed, "sat", &denoms);

    let spent_repo = Arc::new(MockSpentSecretRepository::new());
    let quote_repo = Arc::new(MockQuoteRepository::new());
    let lightning = Arc::new(MockLightningProvider::new());

    let mint_service = MintService::new(
        mint_keyset.clone(),
        spent_repo.clone(),
        quote_repo.clone(),
        quote_repo.clone(),
        lightning.clone(),
        1, // 1% fee
    );

    // 2. Create mint quote for 100 sats
    let quote = mint_service.create_mint_quote(100, 3600).await.unwrap();
    assert_eq!(quote.amount_sats, 100);
    assert_eq!(quote.fee_sats, 1);
    assert_eq!(quote.net_sats, 99);

    // 3. User creates blinded messages for 99 sats (64 + 32 + 2 + 1)
    let output_amounts = vec![64, 32, 2, 1];
    let mut blinding_factors = Vec::new();
    let mut secrets = Vec::new();
    let mut blinded_messages = Vec::new();

    for amount in &output_amounts {
        let secret = format!("user_secret_{}_{}", amount, rand::random::<u64>());
        let r = Scalar::random(&mut rng);
        let (b_prime, _) = blind_message(secret.as_bytes(), &r).unwrap();

        blinding_factors.push(r);
        secrets.push(secret);
        blinded_messages.push(BlindedMessage {
            amount: *amount,
            id: mint_keyset.keyset.id.clone(),
            B_: point_to_hex(&b_prime),
        });
    }

    // 4. Mint tokens
    let blind_signatures = mint_service
        .mint_tokens(quote.id, blinded_messages)
        .await
        .unwrap();

    assert_eq!(blind_signatures.len(), 4);

    // 5. Client unblinds signatures to construct Cashu proofs
    let mut proofs = Vec::new();
    for i in 0..blind_signatures.len() {
        let sig = &blind_signatures[i];
        let c_prime = point_from_hex(&sig.C_).unwrap();
        let pubkey_hex = mint_keyset.get_pubkey(sig.amount).unwrap();
        let k_pub = k256::PublicKey::from_sec1_bytes(&hex::decode(pubkey_hex).unwrap()).unwrap();

        let c = unblind_signature(&c_prime, &blinding_factors[i], &k_pub);
        let c_hex = point_to_hex(&c);

        proofs.push(Proof {
            amount: sig.amount,
            id: mint_keyset.keyset.id.clone(),
            secret: secrets[i].clone(),
            C: c_hex,
        });
    }

    // 6. Swap proofs (split 64 sat proof into 32 + 32)
    let input_proof = vec![proofs[0].clone()]; // 64 sat proof
    let swap_r1 = Scalar::random(&mut rng);
    let swap_r2 = Scalar::random(&mut rng);
    let secret1 = "swap_secret_32_a";
    let secret2 = "swap_secret_32_b";

    let (b_prime1, _) = blind_message(secret1.as_bytes(), &swap_r1).unwrap();
    let (b_prime2, _) = blind_message(secret2.as_bytes(), &swap_r2).unwrap();

    let swap_outputs = vec![
        BlindedMessage {
            amount: 32,
            id: mint_keyset.keyset.id.clone(),
            B_: point_to_hex(&b_prime1),
        },
        BlindedMessage {
            amount: 32,
            id: mint_keyset.keyset.id.clone(),
            B_: point_to_hex(&b_prime2),
        },
    ];

    let swap_sigs = mint_service
        .swap(input_proof.clone(), swap_outputs)
        .await
        .unwrap();

    assert_eq!(swap_sigs.len(), 2);

    // 7. Verify original 64-sat proof is now spent
    let state = mint_service
        .check_state(&[input_proof[0].secret.clone()])
        .await
        .unwrap();
    assert_eq!(state[0].1, true); // spent!

    // 8. Attempting double-spend of original proof fails
    let double_spend_res = mint_service
        .swap(input_proof, vec![])
        .await;
    assert!(double_spend_res.is_err());
}
