use protoforge_core::{
    receive_segments, send_segments, CancelToken, OutboundSegment, ReliabilityMode, TransportConfig,
};
use protoforge_netem::{run_relay, DirectionImpairment, NetemConfig, NetemHandle, NetemPreset};
use protoforge_wire::PacketFlags;
use std::sync::Arc;
use tokio::net::UdpSocket;

async fn test_under_impairment(mode: ReliabilityMode, cc_enabled: bool, imp: DirectionImpairment) {
    let rx_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let rx_addr = rx_sock.local_addr().unwrap();

    let relay_sock = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
    let relay_addr = relay_sock.local_addr().unwrap();

    let tx_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();

    let netem_cfg = NetemConfig {
        preset: NetemPreset::Custom,
        forward: imp.clone(),
        reverse: DirectionImpairment {
            loss_pct: imp.loss_pct * 0.5,
            latency_ms: imp.latency_ms,
            jitter_ms: imp.jitter_ms,
            corruption_pct: imp.corruption_pct * 0.5,
            duplication_pct: imp.duplication_pct,
            reordering_pct: imp.reordering_pct,
            bandwidth_kbps: 0.0,
            queue_capacity: 128,
        },
        seed: 0xBEEF,
    };
    let handle = NetemHandle::new(netem_cfg);
    let relay_handle = handle.clone();
    let relay_task = tokio::spawn(async move {
        let _ = run_relay(relay_sock, rx_addr, relay_handle, None).await;
    });

    let t_cfg = TransportConfig {
        mode,
        window_size: 8,
        rx_buffer_capacity: 16,
        congestion_control_enabled: cc_enabled,
        initial_rto_ms: 80,
        min_rto_ms: 30,
        max_rto_ms: 1000,
        max_retransmits: 30,
        ..Default::default()
    };
    let rx_cfg = t_cfg.clone();

    let rx_task = tokio::spawn(async move {
        let mut received = Vec::new();
        receive_segments(&rx_sock, &rx_cfg, None, &CancelToken::new(), |_, data| {
            received.extend_from_slice(data);
            Ok(())
        })
        .await
        .unwrap();
        received
    });

    let mut expected = Vec::new();
    let mut segs = Vec::new();
    for i in 0..24 {
        let chunk = vec![(i * 7 + 3) as u8; 256];
        expected.extend_from_slice(&chunk);
        segs.push(OutboundSegment {
            flags: PacketFlags::NONE,
            payload: chunk,
        });
    }

    let stats = send_segments(
        &tx_sock,
        relay_addr,
        &segs,
        "impaired.bin",
        expected.len() as u64,
        "hash",
        &t_cfg,
        None,
        &CancelToken::new(),
    )
    .await
    .unwrap();

    let received = rx_task.await.unwrap();
    handle.shutdown();
    let _ = relay_task.await;

    assert!(stats.success);
    assert!(
        stats.retransmissions > 0,
        "expected retransmissions under loss/corruption"
    );
    assert_eq!(received, expected);
}

#[tokio::test]
async fn stop_and_wait_recovers_from_loss_and_corruption() {
    let imp = DirectionImpairment {
        loss_pct: 12.0,
        latency_ms: 5.0,
        jitter_ms: 2.0,
        corruption_pct: 5.0,
        duplication_pct: 5.0,
        reordering_pct: 0.0,
        bandwidth_kbps: 0.0,
        queue_capacity: 128,
    };
    test_under_impairment(ReliabilityMode::StopAndWait, false, imp).await;
}

#[tokio::test]
async fn go_back_n_recovers_from_loss_reorder_and_duplication() {
    let imp = DirectionImpairment {
        loss_pct: 10.0,
        latency_ms: 8.0,
        jitter_ms: 3.0,
        corruption_pct: 5.0,
        duplication_pct: 5.0,
        reordering_pct: 10.0,
        bandwidth_kbps: 0.0,
        queue_capacity: 128,
    };
    test_under_impairment(ReliabilityMode::GoBackN, true, imp).await;
}

#[tokio::test]
async fn selective_repeat_recovers_from_loss_reorder_and_corruption() {
    let imp = DirectionImpairment {
        loss_pct: 15.0,
        latency_ms: 8.0,
        jitter_ms: 3.0,
        corruption_pct: 5.0,
        duplication_pct: 5.0,
        reordering_pct: 15.0,
        bandwidth_kbps: 0.0,
        queue_capacity: 128,
    };
    test_under_impairment(ReliabilityMode::SelectiveRepeat, true, imp).await;
}
