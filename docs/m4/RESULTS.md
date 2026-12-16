# Apple M4 results

Time in ms or memory in MiB, shown as median / p95. The last two columns separate the orders. Negative percentages mean less time or memory for Rust. The render row includes Chrome and native presentation differences. Other rows use Node and native Rust.

| Workload | Rust | JS | Paired | 95% range | Rust first | JS first |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 100k moving objects | 30.43 / 35.40 | 34.30 / 40.55 | -11.8% | -13.5 to -10.5% | -12.0% | -11.5% |
| 50k leaves | 3.48 / 4.78 | 4.17 / 6.65 | -19.6% | -26.5 to -12.6% | -21.6% | -17.6% |
| 16k cloth particles | 1.13 / 1.26 | 2.31 / 2.55 | -50.6% | -52.6 to -47.6% | -52.4% | -48.6% |
| Terrain OBJ parse | 83.19 / 109.22 | 162.39 / 184.23 | -47.5% | -50.0 to -44.8% | -48.7% | -46.2% |
| Cerberus OBJ parse | 16.17 / 22.38 | 36.46 / 45.66 | -54.9% | -55.6 to -54.1% | -55.4% | -54.3% |
| Terrain read + parse | 88.65 / 103.69 | 175.30 / 266.23 | -51.3% | -56.3 to -47.1% | -53.9% | -48.4% |
| Terrain peak RSS | 110.12 / 110.16 | 363.54 / 363.84 | -69.6% | -69.7 to -69.6% | -69.6% | -69.7% |
| Process through load | 94.22 / 110.95 | 212.40 / 328.43 | -57.7% | -61.7 to -54.4% | -59.9% | -55.3% |
| First graph traversal | 4.46 / 8.05 | 13.71 / 17.84 | -67.5% | -70.4 to -63.1% | -66.8% | -68.3% |
| Graph peak RSS | 103.34 / 103.38 | 209.40 / 210.42 | -50.5% | -50.8 to -50.1% | -50.3% | -50.7% |
| Process through cull | 17.23 / 22.42 | 122.55 / 186.62 | -86.0% | -87.3 to -85.0% | -86.6% | -85.4% |
| Terrain long warm-up | 81.81 / 86.24 | 156.65 / 170.35 | -48.1% | -49.1 to -47.2% | -47.6% | -48.5% |

[Method and reproduction](README.md) · [Machine-readable summary](stress/summary.json) · [Raw data](stress/results)
