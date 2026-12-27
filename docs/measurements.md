# GameDock resource use

[English](../README.md) · [العربية](#العربية)

Three runs of the Windows x64 **1.14.9** release executable on 27 December 2026. These figures describe one Windows session with a sample library and no game running.

| Run | Elapsed | CPU time | Mean CPU (16 logical processors) | Peak working set | Peak private working set |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 | 60.368 s | 296.875 ms | 0.031% | 11.23 MiB | 1.59 MiB |
| 2 | 60.362 s | 296.875 ms | 0.031% | 11.22 MiB | 1.59 MiB |
| 3 | 60.434 s | 265.625 ms | 0.027% | 11.23 MiB | 1.60 MiB |

## Repeat the measurement

Launch `GameDock.exe --bench` in a fresh writable folder for each run. The [benchmark](https://github.com/bakR012/GameDock/blob/v1.14.9/native/src/main.rs) samples memory once per second and writes `native-metrics.csv`. It spends 20 seconds each on the standard dock, performance sensor sampling and the hidden dock. Peak figures use the largest sample across all three phases. Total working set includes shared pages.

For CPU, divide the process's total processor time by elapsed time and logical processor count, then multiply by 100. The three-run mean is about 0.030%. The test does not measure GPU load, in-game FPS impact, open settings, paid themes or the memory footprint of a full personal library.

## العربية

أجرينا ثلاث جولات على إصدار 1.14.9 بمكتبة تجريبية من دون تشغيل لعبة. استمرت كل جولة دقيقة تقريباً، موزعة بين الشريط العادي وقياس المؤشرات وإخفاء الشريط. سجّلنا الذاكرة كل ثانية. بلغت أعلى قراءة إجمالية مقيمة 11.23 ميبي بايت، وبلغ متوسط المعالج نحو 0.030% من قدرة الجهاز. تختلف النتائج حسب الجهاز والمكتبة والمظهر. لم نقس أثر التطبيق على إطارات الألعاب في هذه التجربة.
