use protoforge_core::{
    receive_segments, send_segments, CancelToken, CoreError, OutboundSegment, ReliabilityMode,
    TransportConfig,
};
use protoforge_wire::PacketFlags;
use tokio::net::UdpSocket;

async fn run_transfer_test(mode: ReliabilityMode, count: usize, payload_len: usize) {
    let rx_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let rx_addr = rx_sock.local_addr().unwrap();
    let tx_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();

    let cfg = TransportConfig {
        mode,
        window_size: 8,
        rx_buffer_capacity: 16,
        ..Default::default()
    };
    let rx_cfg = cfg.clone();
    let cancel_rx = CancelToken::new();
    let cancel_tx = CancelToken::new();

    let rx_handle = tokio::spawn(async move {
        let mut received = Vec::new();
        receive_segments(&rx_sock, &rx_cfg, None, &cancel_rx, |_flags, data| {
            received.extend_from_slice(data);
            Ok(())
        })
        .await
        .unwrap();
        received
    });

    let mut expected = Vec::new();
    let mut segments = Vec::with_capacity(count);
    for i in 0..count {
        let chunk: Vec<u8> = (0..payload_len)
            .map(|j| ((i * 31 + j * 17) & 0xFF) as u8)
            .collect();
        expected.extend_from_slice(&chunk);
        segments.push(OutboundSegment {
            flags: PacketFlags::NONE,
            payload: chunk,
        });
    }

    let stats = send_segments(
        &tx_sock,
        rx_addr,
        &segments,
        "test.bin",
        expected.len() as u64,
        "dummy",
        &cfg,
        None,
        &cancel_tx,
    )
    .await
    .unwrap();

    let received = rx_handle.await.unwrap();
    assert!(stats.success);
    assert_eq!(received, expected);
}

#[tokio::test]
async fn stop_and_wait_localhost_udp() {
    run_transfer_test(ReliabilityMode::StopAndWait, 12, 256).await;
}

#[tokio::test]
async fn go_back_n_localhost_udp() {
    run_transfer_test(ReliabilityMode::GoBackN, 40, 512).await;
}

#[tokio::test]
async fn selective_repeat_localhost_udp() {
    run_transfer_test(ReliabilityMode::SelectiveRepeat, 40, 512).await;
}

#[tokio::test]
async fn unavailable_receiver_times_out() {
    let tx_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    // Bind and immediately drop a socket to get an unused port
    let dead_addr = {
        let tmp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        tmp.local_addr().unwrap()
    };
    let cfg = TransportConfig {
        handshake_timeout_ms: 250,
        initial_rto_ms: 60,
        ..Default::default()
    };
    let segs = vec![OutboundSegment {
        flags: PacketFlags::NONE,
        payload: b"hello".to_vec(),
    }];
    let res = send_segments(
        &tx_sock,
        dead_addr,
        &segs,
        "dead.bin",
        5,
        "0",
        &cfg,
        None,
        &CancelToken::new(),
    )
    .await;
    assert!(matches!(res, Err(CoreError::Timeout(_))));
}
