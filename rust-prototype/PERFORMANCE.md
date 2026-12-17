# Local prototype measurements

Measured on the development Windows device on 22 October 2026, using an optimized native Rust executable. The existing installed C# Kien process was stopped during the sample.

## GPU renderer follow-up

The live renderer was replaced with Direct2D/DirectWrite on D3D11 + DirectComposition after the first GDI+ prototype had visibly rough animation. It follows the compositor refresh rather than a 33 ms WM_TIMER. UI geometry and vector controls now follow the WPF source.

Two local 12-second synthetic exercises after warmup gave median intervals of 16.65 / 16.67 ms (approximately 60 FPS), p95 17.84 / 17.79 ms, and p99 18.48 / 18.57 ms. CPU draw-submission p95 was 2.58 / 2.94 ms. Each run had one interval over 1.5 times its median; the longest interval in the second run was 54.88 ms. No renderer error was reported. This is not a guarantee of hitch-free playback or visual parity. Small final typography/corner updates followed these samples.

The exercise covers page changes, open/close and a simulated volume bar, without changing hardware levels. Scheduling intervals are not screen-photon latency, and CPU draw submission is not GPU execution time. Initial hardware failure reports an explicit GDI+ fallback. Diagnostics include the selected renderer and runtime rendering error.

Raw local result: `artifacts/frame-benchmark-gpu.json`.

After adding the WPF-style page body transition, a further 12-second synthetic sample (primary pages, lyrics, expansion/collapse and a visual volume flyout) recorded median interval 16.67 ms, p95 17.96 ms, p99 18.49 ms and maximum 19.07 ms. Zero intervals exceeded 1.5 times the median. CPU draw submission p95 was 2.48 ms; no render error was reported. A final small section-title fade update followed this sample. Raw result: `artifacts/frame-benchmark-transition.json`.

The Shelf gradient/ripple and proximity-arrow revision was exercised in the same synthetic test: median frame interval 16.67 ms, p95 17.79 ms, p99 18.27 ms, maximum 18.68 ms, zero intervals over 1.5 times the median and CPU draw submission p95 2.74 ms. No renderer error was reported. Native captures confirmed the hidden/visible arrow states and left/right cursor light pools. A final small drop-to-hover fade handoff change followed this sample. Raw result: `artifacts/frame-benchmark-glow.json`.

The final packaged GPU build was then sampled during real active music playback (35 lyric lines, three Shelf entries): CPU approximately 0.457% normalized across logical processors over a roughly ten-second CPU interval, private working set 38.6 MB, total working set 95.5 MB, committed memory 62.8 MB and 1,422 handles. Collection including the CIM memory counter took 12.13 seconds. Diagnostics confirmed the hardware renderer, audio readiness, brightness 70%, desktop pinning and no renderer error. This short startup sample is not a controlled comparison with the earlier paused-media GDI+ sample, nor a maximum. GPU driver/font resources increase memory compared with that earlier renderer.

Raw local result: `artifacts/perf-rust-gpu-live.json`. The final executable is approximately 1.46 MB and the complete demo ZIP including IPADIC and notices is approximately 14.20 MB.

## Earlier GDI+ paused media sample (not the new GPU build)

15-second warmup, then 20.2 seconds of sampling; Music view, media paused, 45 cached lyric lines and three Shelf entries. CPU is normalized across all logical processors, as in Task Manager.

| Metric | Result |
| --- | ---: |
| CPU average | 0.087% |
| Private working set | 6.2 MB |
| Total working set | 40.3 MB |
| Private committed memory | 9.6 MB |
| Handles | 379 |

Private working set is the process's resident private memory; total working set also includes shared resident pages. Committed memory is another measure and should not be compared directly with the Task Manager Memory column.

This sample is not a maximum or a controlled feature-by-feature comparison with WPF. CPU and memory can rise during animation, album decoding, lyric lookup, and conversion. The Japanese dictionary is present on disk but is mapped and parsed only when a song needs local Japanese conversion, then released. Romanized results are cached.

## Brightness event check

The native worker changed brightness from 70% to 71%, received the WMI event after 125 ms, and confirmed restoration to 70%. The event arrived before the 15-second fallback refresh. This measures worker request to event receipt, including the brightness write; it does not measure screen-pixel presentation latency.

## Earlier GDI+ files and service status

- Executable: approximately 1.41 MB.
- Complete demo folder, including offline Japanese dictionary and dependency notices: approximately 52.68 MB.
- ZIP: approximately 14.17 MB.
- Diagnostics confirmed CoreAudio readiness, brightness availability, media/lyric retrieval, and Explorer desktop pinning.
- Nine unit/integration tests passed, including kanji reading with the existing IPADIC data.

Raw local results: `artifacts/perf-rust-prototype-final.json` and `%LOCALAPPDATA%/KienRustPrototype/brightness-probe.json`. The sample executable was from the same prototype backend; the final refresh also aligned the romanization button's illumination with the existing app and restored video classification.
