| dataset | ef | clients | KiviDB 1.3.0 | Redis 8.12.2 + query engine | Valkey 9.2.2 bundle (valkey-search) | Dragonfly 2.2.0 |
|---|---:|---:|---|---|---|---|
| glove-25-angular | 64 | 100 | 91,528 q/s, recall 0.9479, p99 1.48 ms | 44,783 q/s, recall 0.9116, p99 3.50 ms | 1,829 q/s, recall 0.9117, p99 58.08 ms | 41,463 q/s, recall 0.9116, p99 4.06 ms |
| glove-25-angular | 128 | 100 | 83,401 q/s, recall 0.9648, p99 1.61 ms | 39,116 q/s, recall 0.9366, p99 3.04 ms | 1,749 q/s, recall 0.9367, p99 60.89 ms | 39,400 q/s, recall 0.9366, p99 5.82 ms |
| glove-25-angular | 256 | 100 | 59,976 q/s, recall 0.9908, p99 2.26 ms | 25,603 q/s, recall 0.9790, p99 4.16 ms | 1,718 q/s, recall 0.9791, p99 61.62 ms | 33,518 q/s, recall 0.9791, p99 5.97 ms |
| glove-25-angular | 512 | 100 | 39,997 q/s, recall 0.9983, p99 3.45 ms | 15,504 q/s, recall 0.9951, p99 6.80 ms | 1,732 q/s, recall 0.9950, p99 60.56 ms | 22,794 q/s, recall 0.9951, p99 8.59 ms |
| dbpedia-openai-100K-1536-angular | 64 | 1 | 1,326 q/s, recall 0.9637, p99 1.05 ms | 1,566 q/s, recall 0.9556, p99 0.88 ms | 1,491 q/s, recall 0.9563, p99 0.96 ms | 1,093 q/s, recall 0.9556, p99 1.21 ms |
| dbpedia-openai-100K-1536-angular | 128 | 1 | 829 q/s, recall 0.9852, p99 1.68 ms | 995 q/s, recall 0.9803, p99 1.34 ms | 942 q/s, recall 0.9799, p99 2.77 ms | 691 q/s, recall 0.9808, p99 1.86 ms |
| dbpedia-openai-100K-1536-angular | 256 | 1 | 501 q/s, recall 0.9937, p99 2.85 ms | 602 q/s, recall 0.9918, p99 2.18 ms | 574 q/s, recall 0.9912, p99 3.15 ms | 431 q/s, recall 0.9922, p99 3.17 ms |
| dbpedia-openai-100K-1536-angular | 128 | 16 | 10,378 q/s, recall 0.9852, p99 2.19 ms | 11,922 q/s, recall 0.9803, p99 1.79 ms | 10,709 q/s, recall 0.9799, p99 3.08 ms | 7,013 q/s, recall 0.9808, p99 2.67 ms |
| dbpedia-openai-100K-1536-angular | 128 | 100 | 15,333 q/s, recall 0.9852, p99 9.51 ms | 12,855 q/s, recall 0.9803, p99 8.37 ms | 14,464 q/s, recall 0.9799, p99 12.80 ms | 13,945 q/s, recall 0.9808, p99 16.61 ms |
| h-and-m-2048-angular-filters | 64 | 1 | 455 q/s, recall 0.9983, p99 17.94 ms | 221 q/s, recall 0.9986, p99 27.54 ms | - | 294 q/s, recall 0.9975, p99 20.50 ms |
| h-and-m-2048-angular-filters | 128 | 1 | 401 q/s, recall 0.9984, p99 10.30 ms | 221 q/s, recall 0.9986, p99 27.53 ms | 34 q/s, recall 0.9969, p99 131.65 ms | 255 q/s, recall 0.9981, p99 26.79 ms |
| h-and-m-2048-angular-filters | 256 | 1 | 351 q/s, recall 0.9985, p99 12.49 ms | 221 q/s, recall 0.9986, p99 27.64 ms | - | 222 q/s, recall 0.9983, p99 35.86 ms |
| h-and-m-2048-angular-filters | 128 | 16 | 4,676 q/s, recall 0.9984, p99 14.49 ms | 2,743 q/s, recall 0.9986, p99 35.14 ms | - | 549 q/s, recall 0.9981, p99 95.52 ms |
| h-and-m-2048-angular-filters | 128 | 100 | 6,935 q/s, recall 0.9984, p99 58.74 ms | 2,795 q/s, recall 0.9986, p99 68.81 ms | 701 q/s, recall 0.9969, p99 312.00 ms | 1,088 q/s, recall 0.9981, p99 183.58 ms |

Ingest (upload + index wait, s):

| dataset | KiviDB 1.3.0 | Redis 8.12.2 + query engine | Valkey 9.2.2 bundle (valkey-search) | Dragonfly 2.2.0 |
|---|---:|---:|---:|---:|
| glove-25-angular | 17.6 | 38.8 | 27.0 | 19.8 |
| dbpedia-openai-100K-1536-angular | 7.6 | 7.4 | 7.5 | 6.1 |
| h-and-m-2048-angular-filters | 8.4 | 8.8 | 8.4 | 6.3 |
