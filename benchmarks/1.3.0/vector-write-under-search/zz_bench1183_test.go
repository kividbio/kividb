package rscserver

// Issue 1183 harness: octelium's own vector backend (vectorBackendSearch.upsert
// and srvVector.SearchVectors) against a server at $KV_ADDR.
//
//   KV_MODE=preload  create the index, load $KV_N vectors
//   KV_MODE=run      64 searchers + one paced writer for $KV_DUR seconds
//
// KV_VARIANT picks the writer's command sequence: full (the real upsert),
// noevict, nolist, nomulti, hsetonly, countonly, setonly.

import (
	"context"
	"encoding/json"
	"fmt"
	"math/rand"
	"os"
	"sort"
	"strconv"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/octelium/octelium/apis/rsc/rvectorv1"
	"github.com/octelium/octelium/cluster/common/vutils"
	"github.com/redis/go-redis/v9"
)

func kvEnvInt(name string, def int) int {
	if v := os.Getenv(name); v != "" {
		n, err := strconv.Atoi(v)
		if err == nil {
			return n
		}
	}
	return def
}

func kvEnv(name, def string) string {
	if v := os.Getenv(name); v != "" {
		return v
	}
	return def
}

func kvVec(r *rand.Rand, dim int) []float32 {
	v := make([]float32, dim)
	for i := range v {
		v[i] = float32(r.NormFloat64())
	}
	return v
}

var kvCollection = []byte("bench-collection")

func kvPartition(i int) []byte { return []byte(fmt.Sprintf("part-%04d", i)) }

func kvClient() *redis.Client {
	return redis.NewClient(&redis.Options{
		Addr:         kvEnv("KV_ADDR", "127.0.0.1:6390"),
		PoolSize:     160,
		MinIdleConns: 80,
		ReadTimeout:  30 * time.Second,
		WriteTimeout: 30 * time.Second,
	})
}

func TestKV1183(t *testing.T) {
	mode := os.Getenv("KV_MODE")
	if mode == "" {
		t.Skip("KV_MODE not set")
	}
	ctx := context.Background()
	dim := kvEnvInt("KV_DIM", 384)
	parts := kvEnvInt("KV_PARTS", 125)
	redisC := kvClient()
	defer redisC.Close()
	b := newVectorBackendSearch(redisC)
	srv := &srvVector{redisC: redisC, backend: b}

	switch mode {
	case "preload":
		kvPreload(t, ctx, redisC, b, dim, parts)
	case "run":
		kvRun(t, ctx, redisC, b, srv, dim, parts)
	default:
		t.Fatalf("unknown KV_MODE %s", mode)
	}
}

func kvPreload(t *testing.T, ctx context.Context, redisC *redis.Client, b *vectorBackendSearch, dim, parts int) {
	n := kvEnvInt("KV_N", 100000)
	algo := kvEnv("KV_ALGO", "HNSW")
	// The index octelium creates, but HNSW (as in the issue) unless KV_ALGO=FLAT:
	// setIndex then finds it there ("already exists") and waits for it.
	vargs := &redis.FTVectorArgs{}
	if algo == "FLAT" {
		vargs.FlatOptions = &redis.FTFlatOptions{Type: "FLOAT32", Dim: dim, DistanceMetric: "COSINE"}
	} else {
		vargs.HNSWOptions = &redis.FTHNSWOptions{Type: "FLOAT32", Dim: dim, DistanceMetric: "COSINE"}
	}
	err := redisC.FTCreate(ctx, getVectorSearchIndex(dim),
		&redis.FTCreateOptions{OnHash: true, Prefix: []any{getVectorSearchEntryPrefix(dim)}},
		&redis.FieldSchema{FieldName: vectorSearchFieldCollection, FieldType: redis.SearchFieldTypeTag},
		&redis.FieldSchema{FieldName: vectorSearchFieldPartition, FieldType: redis.SearchFieldTypeTag},
		&redis.FieldSchema{FieldName: vectorSearchFieldExpiresAt, FieldType: redis.SearchFieldTypeNumeric, Sortable: true},
		&redis.FieldSchema{FieldName: vectorSearchFieldVector, FieldType: redis.SearchFieldTypeVector, VectorArgs: vargs},
	).Err()
	if err != nil && !isRedisIndexExistsErr(err) {
		t.Fatalf("FT.CREATE: %v", err)
	}
	per := n / parts
	batch := 200
	type job struct{ part, from, to int }
	jobs := make(chan job, 1024)
	var wg sync.WaitGroup
	var errs atomic.Int64
	start := time.Now()
	for w := 0; w < kvEnvInt("KV_PRELOAD_WORKERS", 16); w++ {
		wg.Add(1)
		go func(w int) {
			defer wg.Done()
			r := rand.New(rand.NewSource(int64(w) + 1))
			for j := range jobs {
				var entries []*rvectorv1.Entry
				for i := j.from; i < j.to; i++ {
					entries = append(entries, &rvectorv1.Entry{
						Id:     []byte(fmt.Sprintf("pre-%d-%d", j.part, i)),
						Vector: kvVec(r, dim),
						Data:   make([]byte, 256),
					})
				}
				now := time.Now()
				if err := b.upsert(ctx, &vectorUpsertOpts{
					collection: kvCollection, partition: kvPartition(j.part), entries: entries,
					dimension: dim, now: now, score: now.Add(24 * time.Hour).UnixMilli(),
				}); err != nil {
					errs.Add(1)
					t.Logf("preload upsert: %v", err)
				}
			}
		}(w)
	}
	for p := 0; p < parts; p++ {
		for i := 0; i < per; i += batch {
			jobs <- job{p, i, min(i+batch, per)}
		}
	}
	close(jobs)
	wg.Wait()
	fmt.Printf("PRELOAD n=%d parts=%d dim=%d algo=%s secs=%.1f errors=%d\n", per*parts, parts, dim, algo, time.Since(start).Seconds(), errs.Load())
}

// upsertVariant is vectorBackendSearch.upsert (vectorsearch.go) with parts
// switched off for the breakdown; "full" calls the real one.
func kvUpsert(ctx context.Context, b *vectorBackendSearch, opts *vectorUpsertOpts, variant string) error {
	if variant == "full" {
		return b.upsert(ctx, opts)
	}
	dimensions := []int{opts.dimension}
	if variant != "nolist" {
		d, err := b.getIndexDimensions(ctx)
		if err != nil {
			return err
		}
		dimensions = d
	}
	ttl := time.UnixMilli(opts.score).Sub(opts.now)
	entry := opts.entries[0]
	entryKey := getVectorSearchEntryKey(opts.dimension, opts.collection, opts.partition, entry.Id)
	fields := map[string]any{
		vectorSearchFieldCollection: vutils.Sha256SumHex(opts.collection),
		vectorSearchFieldPartition:  vutils.Sha256SumHex(opts.partition),
		vectorSearchFieldExpiresAt:  opts.score,
		vectorSearchFieldVector:     encodeVector(normalizeVector(entry.Vector)),
		vectorSearchFieldID:         entry.Id,
	}
	dataKey := getVectorSearchDataKey(opts.collection, opts.partition, entry.Id)
	switch variant {
	case "countonly":
		// the count FT.SEARCH alone, no write
	case "setonly":
		pipe := b.redisC.TxPipeline()
		pipe.Set(ctx, dataKey, entry.Data, ttl)
		if _, err := pipe.Exec(ctx); err != nil {
			return err
		}
		return nil
	case "hsetonly":
		if err := b.redisC.HSet(ctx, entryKey, fields).Err(); err != nil {
			return err
		}
		return nil
	case "nomulti":
		pipe := b.redisC.Pipeline()
		pipe.HSet(ctx, entryKey, fields)
		pipe.Set(ctx, dataKey, entry.Data, ttl)
		pipe.PExpire(ctx, entryKey, ttl)
		if _, err := pipe.Exec(ctx); err != nil {
			return err
		}
	default:
		pipe := b.redisC.TxPipeline()
		pipe.HSet(ctx, entryKey, fields)
		pipe.Set(ctx, dataKey, entry.Data, ttl)
		pipe.PExpire(ctx, entryKey, ttl)
		if _, err := pipe.Exec(ctx); err != nil {
			return err
		}
	}
	if variant == "noevict" {
		return nil
	}
	return b.evict(ctx, opts, dimensions)
}

func kvPct(xs []time.Duration, p float64) float64 {
	if len(xs) == 0 {
		return 0
	}
	sort.Slice(xs, func(i, j int) bool { return xs[i] < xs[j] })
	i := int(float64(len(xs)-1) * p)
	return float64(xs[i].Microseconds()) / 1000
}

func kvRun(t *testing.T, ctx context.Context, redisC *redis.Client, b *vectorBackendSearch, srv *srvVector, dim, parts int) {
	searchers := kvEnvInt("KV_SEARCHERS", 64)
	rate := kvEnvInt("KV_RATE", 0)
	secs := kvEnvInt("KV_DUR", 15)
	variant := kvEnv("KV_VARIANT", "full")
	writers := kvEnvInt("KV_WRITERS", 64)
	label := kvEnv("KV_LABEL", "")
	// warm the backend's index cache as the real server has it
	if err := b.setIndex(ctx, dim); err != nil {
		t.Fatalf("setIndex: %v", err)
	}
	deadline := time.Now().Add(time.Duration(secs) * time.Second)
	var searches, writes, serr, werr atomic.Int64
	var mu sync.Mutex
	var slat, wlat []time.Duration
	var wg sync.WaitGroup
	for s := 0; s < searchers; s++ {
		wg.Add(1)
		go func(s int) {
			defer wg.Done()
			r := rand.New(rand.NewSource(int64(s)*7919 + time.Now().UnixNano()))
			var local []time.Duration
			for time.Now().Before(deadline) {
				t0 := time.Now()
				_, err := srv.SearchVectors(ctx, &rvectorv1.SearchVectorsRequest{
					Collection: kvCollection, Partition: kvPartition(r.Intn(parts)),
					Vector: kvVec(r, dim), Limit: 4,
				})
				if err != nil {
					serr.Add(1)
					continue
				}
				local = append(local, time.Since(t0))
				searches.Add(1)
			}
			mu.Lock()
			slat = append(slat, local...)
			mu.Unlock()
		}(s)
	}
	var seq atomic.Int64
	seq.Store(time.Now().UnixNano())
	// Open loop: an upsert is started every 1/rate s, up to `writers` in
	// flight (a tick that finds them all busy is skipped); writes/s counts
	// the upserts completed before the deadline.
	if rate > 0 {
		interval := time.Second / time.Duration(rate)
		sem := make(chan struct{}, writers)
		wg.Add(1)
		go func() {
			defer wg.Done()
			r := rand.New(rand.NewSource(time.Now().UnixNano()))
			next := time.Now()
			for time.Now().Before(deadline) {
				if d := time.Until(next); d > 0 {
					time.Sleep(d)
				}
				next = next.Add(interval)
				select {
				case sem <- struct{}{}:
				default:
					continue
				}
				part := r.Intn(parts)
				vec := kvVec(r, dim)
				wg.Add(1)
				go func() {
					defer wg.Done()
					defer func() { <-sem }()
					now := time.Now()
					err := kvUpsert(ctx, b, &vectorUpsertOpts{
						collection: kvCollection, partition: kvPartition(part),
						entries: []*rvectorv1.Entry{{
							Id:     []byte(fmt.Sprintf("w-%d", seq.Add(1))),
							Vector: vec,
							Data:   make([]byte, 256),
						}},
						dimension: dim, now: now, score: now.Add(time.Hour).UnixMilli(),
					}, variant)
					if err != nil {
						werr.Add(1)
						if werr.Load() < 5 {
							t.Logf("upsert: %v", err)
						}
						return
					}
					if time.Now().After(deadline) {
						return
					}
					mu.Lock()
					wlat = append(wlat, time.Since(now))
					mu.Unlock()
					writes.Add(1)
				}()
			}
		}()
	}
	wg.Wait()
	out := map[string]any{
		"label": label, "variant": variant, "rate": rate, "secs": secs,
		"qps":     float64(searches.Load()) / float64(secs),
		"wps":     float64(writes.Load()) / float64(secs),
		"s_p50":   kvPct(slat, 0.5), "s_p99": kvPct(slat, 0.99),
		"w_p50":   kvPct(wlat, 0.5), "w_p99": kvPct(wlat, 0.99),
		"s_err":   serr.Load(), "w_err": werr.Load(),
	}
	j, _ := json.Marshal(out)
	fmt.Printf("RESULT %s\n", j)
}
