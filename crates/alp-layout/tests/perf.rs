//! Performance budget: 500 nodes / 700 edges in under 500 ms (release only).

mod support;

use std::time::Instant;

use alp_layout::{layered, CoordAlgo, Direction, Options, Routing};

/// Deterministic pseudo-random graph with mostly forward edges and a few back edges.
pub fn big(n: usize, m: usize) -> alp_layout::Graph {
    let mut s = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move |k: usize| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s % k as u64) as usize
    };
    let mut edges = Vec::new();
    for i in 1..n {
        edges.push((next(i), i));
    }
    while edges.len() < m {
        let (a, b) = (next(n), next(n));
        edges.push((a, b));
    }
    support::simple(n, &edges, Direction::TB)
}

fn run(n: usize, m: usize, budget_ms: Option<u128>) {
    run_with(n, m, budget_ms, &Options::default());
}

fn run_with(n: usize, m: usize, budget_ms: Option<u128>, o: &Options) {
    let g = big(n, m);
    let t = Instant::now();
    let l = layered(&g, o);
    let ms = t.elapsed().as_millis();
    eprintln!("layered {n} nodes / {m} edges: {ms} ms");
    assert_eq!(l.rects.len(), n);
    if let Some(b) = budget_ms {
        assert!(ms < b, "{ms} ms exceeds {b} ms");
    }
}

#[test]
fn five_hundred_nodes() {
    run(500, 700, (!cfg!(debug_assertions)).then_some(500));
}

#[test]
fn two_thousand_nodes() {
    run(2000, 2800, (!cfg!(debug_assertions)).then_some(5000));
}

#[test]
fn five_hundred_nodes_brandes_koepf_orthogonal() {
    let o = Options {
        coord: CoordAlgo::BrandesKoepf,
        routing: Routing::Orthogonal,
        ..Options::default()
    };
    run_with(500, 700, (!cfg!(debug_assertions)).then_some(500), &o);
}

#[test]
fn two_thousand_nodes_brandes_koepf_orthogonal() {
    let o = Options {
        coord: CoordAlgo::BrandesKoepf,
        routing: Routing::Orthogonal,
        ..Options::default()
    };
    run_with(2000, 2800, (!cfg!(debug_assertions)).then_some(5000), &o);
}
