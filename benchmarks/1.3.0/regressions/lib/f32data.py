"""The 768-dimension text embeddings of suites 26 and 44 (`cohere768`).

YoKONCy/Cohere-1M-wikipedia-768d on Hugging Face (Apache-2.0): 1,000,000
embeddings of English Wikipedia passages made by Cohere's multilingual-22-12
model, as headerless row-major float32 (`cohere_train.f32`), and 1,000 query
vectors of the same kind (`cohere_test.f32`). The files are fetched at a fixed
repository revision and every byte that is used is checked against a SHA-256
pinned here:

  - up to 100,000 vectors: the first 307,200,000 bytes of cohere_train.f32,
    fetched with an HTTP range request (`PARTS`), 307 MB;
  - more (the 1,000,000-vector configurations): the whole file, 3.07 GB;
  - the queries: the whole of cohere_test.f32, 3 MB.

The vectors are stored as they come (their norms are about 14, not 1); every
server is given cosine distance, which does not depend on it.
"""
import hashlib
import os
import shutil
import urllib.error
import urllib.request

REVISION = "25ad59fd88a30aec3370cbc4c46dcbfc1e19591f"
BASE = "https://huggingface.co/datasets/YoKONCy/Cohere-1M-wikipedia-768d/resolve/" + REVISION
DIM = 768
TRAIN = "cohere_train.f32"
TRAIN_SHA256 = "d4bd7224f525ff1722ef4a77d0437a01c5f2c624857ead009f0a9c0e8e167961"
TEST = "cohere_test.f32"
TEST_SHA256 = "03139cf22783b7bac9278264cfc515682a268ca14162e0c850618eebfb811ab3"
# vectors in the prefix: SHA-256 of its first vectors * DIM * 4 bytes
PARTS = {100_000: "dedeeb3ed5b475c4c34632f44e4802c5e8ed4e1106abe224b9c1b6021b8853a1"}
URLS = (BASE + "/" + TRAIN, BASE + "/" + TEST)


def _sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def _download(url, path, nbytes=None):
    part = path + ".part"
    headers = {"User-Agent": "kividb-regress"}
    if nbytes is not None:
        headers["Range"] = "bytes=0-%d" % (nbytes - 1)
    req = urllib.request.Request(url, headers=headers)
    try:
        with urllib.request.urlopen(req, timeout=60) as r, open(part, "wb") as f:
            shutil.copyfileobj(r, f, 1 << 20)
    except (urllib.error.URLError, OSError) as e:
        raise RuntimeError("dataset host does not answer: %s (%s)" % (url, e))
    os.replace(part, path)


def _file(directory, name, url, sha256, nbytes=None):
    path = os.path.join(directory, name)
    if not os.path.exists(path):
        _download(url, path, nbytes)
    got = _sha256(path)
    if got != sha256:
        raise RuntimeError("%s: SHA-256 %s, want %s (delete it to fetch it again)" % (path, got, sha256))
    return path


def load(directory, n, nq):
    """(path of the vectors' file, n vectors, nq queries), numpy float32."""
    import numpy as np
    prefix = next((v for v in sorted(PARTS) if n <= v), None)
    if prefix is not None:
        path = _file(directory, "cohere_train.first%d.f32" % prefix, BASE + "/" + TRAIN,
                     PARTS[prefix], prefix * DIM * 4)
    else:
        path = _file(directory, TRAIN, BASE + "/" + TRAIN, TRAIN_SHA256)
        if n > 1_000_000:
            raise RuntimeError("cohere768 holds 1,000,000 vectors, not %d" % n)
    qpath = _file(directory, TEST, BASE + "/" + TEST, TEST_SHA256)
    data = np.fromfile(path, dtype="<f4", count=n * DIM).reshape(n, DIM)
    queries = np.fromfile(qpath, dtype="<f4", count=nq * DIM).reshape(nq, DIM)
    return path, np.ascontiguousarray(data), np.ascontiguousarray(queries)
