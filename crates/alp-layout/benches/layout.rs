//! Criterion benchmarks for the layered layout.

use alp_layout::{layered, CoordAlgo, Direction, Edge, Graph, Node, Options, Routing, Size};
use criterion::{criterion_group, criterion_main, Criterion};

fn graph(n: usize, m: usize) -> Graph {
    let mut s = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move |k: usize| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s % k as u64) as usize
    };
    let mut pairs: Vec<(usize, usize)> = (1..n).map(|i| (next(i), i)).collect();
    while pairs.len() < m {
        pairs.push((next(n), next(n)));
    }
    Graph {
        direction: Direction::TB,
        nodes: (0..n)
            .map(|i| Node {
                id: i as u64,
                size: Size::new(60.0 + (i % 3) as f64 * 20.0, 30.0),
                cluster: None,
            })
            .collect(),
        edges: pairs
            .into_iter()
            .map(|(a, b)| Edge {
                from: a as u64,
                to: b as u64,
                min_len: 1,
                label: None,
            })
            .collect(),
        clusters: Vec::new(),
    }
}

fn bench(c: &mut Criterion) {
    let o = Options::default();
    let small = graph(500, 700);
    let large = graph(2000, 2800);
    c.bench_function("layered_500_nodes_700_edges", |b| {
        b.iter(|| layered(&small, &o))
    });
    let bk = Options {
        coord: CoordAlgo::BrandesKoepf,
        ..Options::default()
    };
    c.bench_function("layered_500_nodes_brandes_koepf", |b| {
        b.iter(|| layered(&small, &bk))
    });
    let ortho = Options {
        routing: Routing::Orthogonal,
        ..Options::default()
    };
    c.bench_function("layered_500_nodes_orthogonal", |b| {
        b.iter(|| layered(&small, &ortho))
    });
    let both = Options {
        coord: CoordAlgo::BrandesKoepf,
        routing: Routing::Orthogonal,
        ..Options::default()
    };
    c.bench_function("layered_500_nodes_bk_orthogonal", |b| {
        b.iter(|| layered(&small, &both))
    });
    let mut group = c.benchmark_group("large");
    group.sample_size(10);
    group.bench_function("layered_2000_nodes_2800_edges", |b| {
        b.iter(|| layered(&large, &o))
    });
    group.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
