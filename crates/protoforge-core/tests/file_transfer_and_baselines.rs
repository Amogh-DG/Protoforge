use protoforge_core::{
    receive_file, run_raw_udp_baseline, run_tcp_baseline, send_file, CancelToken, ReliabilityMode,
    TransportConfig,
};
use std::fs;
use tokio::net::UdpSocket;

#[tokio::test]
async fn end_to_end_file_transfer_with_sha256_verification() {
    let temp_dir = std::env::temp_dir().join("protoforge_test_xfer");
    let src_dir = temp_dir.join("src");
    let dst_dir = temp_dir.join("dst");
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&dst_dir).unwrap();

    let src_file = src_dir.join("sample_payload.bin");
    let data: Vec<u8> = (0..45_000).map(|i| ((i * 29 + 11) & 0xFF) as u8).collect();
    fs::write(&src_file, &data).unwrap();

    let rx_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let rx_addr = rx_sock.local_addr().unwrap();
    let tx_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();

    let cfg = TransportConfig {
        mode: ReliabilityMode::SelectiveRepeat,
        window_size: 12,
        congestion_control_enabled: true,
        ..Default::default()
    };
    let rx_cfg = cfg.clone();

    let dst_clone = dst_dir.clone();
    let rx_task = tokio::spawn(async move {
        receive_file(&rx_sock, &dst_clone, &rx_cfg, None, &CancelToken::new())
            .await
            .unwrap()
    });

    let tx_stats = send_file(
        &tx_sock,
        rx_addr,
        &src_file,
        &cfg,
        None,
        &CancelToken::new(),
    )
    .await
    .unwrap();
    let rx_stats = rx_task.await.unwrap();

    assert!(tx_stats.success);
    assert!(rx_stats.integrity_verified);
    assert_eq!(rx_stats.sha256_expected, rx_stats.sha256_actual);
    let received_bytes = fs::read(dst_dir.join("sample_payload.bin")).unwrap();
    assert_eq!(received_bytes, data);

    let _ = fs::remove_dir_all(&temp_dir);
}

#[tokio::test]
async fn tcp_and_raw_udp_baselines_work() {
    let payload = vec![0x3C; 32 * 1024];
    let tcp = run_tcp_baseline(&payload).await.unwrap();
    assert!(tcp.integrity_verified);
    assert!(tcp.goodput_kbps > 0.0);

    let rx_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let rx_addr = rx_sock.local_addr().unwrap();
    let udp = run_raw_udp_baseline(rx_sock, rx_addr, &payload, 1024)
        .await
        .unwrap();
    assert!(udp.goodput_kbps > 0.0);
}
