# GameDock resource use

[English](../README.md) · [العربية](#العربية)

## 1.15.9 · Local Windows preview

One 60-second run of the R5 binary using `tools/Measure.ps1` and `--bench-local` on 31 December 2026. The benchmark loaded a local library snapshot. Each phase has 20 samples. CPU usage averaged approximately 0.086% of total processor capacity over the run.

| Phase | Peak working set | Peak private working set | Peak private bytes |
| --- | ---: | ---: | ---: |
| Standard | 26.58 MiB | 2.82 MiB | 5.02 MiB |
| Performance sensors | 27.86 MiB | 2.95 MiB | 5.87 MiB |
| Hidden | 27.81 MiB | 2.93 MiB | 5.82 MiB |

No process-specific GPU samples were available. This run does not measure login speed, frame times in games or the cost of an open settings window. The earlier test used a different library, so the results cannot establish a regression.

## 1.14.9 · Sample library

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

في اختبار واحد لنسخة المعاينة المحلية 1.15.9 بمكتبة محلية، سجّلنا ٢٠ عيّنة لكل حالة خلال دقيقة. بلغت ذروة الذاكرة المقيمة الإجمالية 27.86 MiB وذروة الذاكرة المقيمة الخاصة 2.95 MiB. متوسط استخدام المعالج قرابة 0.086% من قدرة الجهاز. لم تتوفر قراءات منفصلة لمعالج الرسوميات. لا يقيس الاختبار سرعة تسجيل الدخول أو الأداء داخل الألعاب، واختلاف المكتبة يمنع المقارنة المباشرة بالإصدار السابق.

أجرينا ثلاث جولات على إصدار 1.14.9 بمكتبة تجريبية من دون تشغيل لعبة. استمرت كل جولة دقيقة تقريباً، موزعة بين الشريط العادي وقياس المؤشرات وإخفاء الشريط. سجّلنا الذاكرة كل ثانية. بلغت أعلى قراءة إجمالية مقيمة 11.23 ميبي بايت، وبلغ متوسط المعالج نحو 0.030% من قدرة الجهاز. تختلف النتائج حسب الجهاز والمكتبة والمظهر. لم نقس أثر التطبيق على إطارات الألعاب في هذه التجربة.
