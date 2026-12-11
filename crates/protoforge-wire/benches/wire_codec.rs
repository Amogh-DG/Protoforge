use criterion::{black_box, criterion_group, criterion_main, Criterion};
use protoforge_wire::{Packet, PacketFlags, PacketType};

fn bench_wire_codec(c: &mut Criterion) {
    let payload = vec![0xAB_u8; 1024];
    let pkt = Packet::new(
        PacketType::Data,
        PacketFlags::NONE,
        0xDEAD_BEEF,
        42,
        0,
        32,
        1234,
        payload,
    );
    let encoded = pkt.encode().unwrap();

    c.bench_function("pfv1_encode_1024B", |b| {
        b.iter(|| black_box(&pkt).encode().unwrap())
    });

    c.bench_function("pfv1_decode_1024B", |b| {
        b.iter(|| Packet::decode(black_box(&encoded)).unwrap())
    });
}

criterion_group!(benches, bench_wire_codec);
criterion_main!(benches);
