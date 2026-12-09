# Portable codescout bundle for Harbor task containers (Debian 12 / glibc 2.36 and newer).
#
# Output stage `out` holds /bundle:
#   bin/codescout       built from the checkout in build context `src`, with local-embed
#   bin/rust-analyzer   rustup component of the builder toolchain; its libs in lib/
#   bin/node            node runtime for pyright
#   pyright/            npm package; bin/pyright-langserver is a wrapper
#   fastembed/          the default embedding model (local:AllMiniLML6V2Q), copied in by build.sh
#   versions.txt, sha256.txt
#
# Mounted read-only at /opt/cs in the task container (see run_arm.sh); PATH and
# FASTEMBED_CACHE_DIR are set in the MCP server's env (mcp-code-intel.json).
#
# Recipe origin: tools/setup-ab-eval/agent-cs.Dockerfile at codescout 89b895005^ (bookworm
# builder + the __isoc23_* shim, because ort's prebuilt onnxruntime references glibc 2.38
# symbols that bookworm's 2.36 lacks).
#
# Build: scripts/build.sh

ARG RUST_BUILDER=rust:1.99.1-bookworm
ARG NODE_IMAGE=node:26-bookworm-slim

FROM ${NODE_IMAGE} AS node
RUN npm install --global --prefix /pyright pyright@1 >/dev/null \
 && /pyright/bin/pyright --version > /pyright-version.txt \
 && mkdir /nodelib \
 && ldd /usr/local/bin/node | awk '$3 ~ /^\// {print $3}' \
    | grep -v -E '/(libc|libm|libpthread|libdl|librt|ld-linux[^/]*)\.so' \
    | xargs -r -I{} cp -L {} /nodelib/

FROM ${RUST_BUILDER} AS codescout
ENV DEBIAN_FRONTEND=noninteractive \
    RUSTUP_TOOLCHAIN=1.99.1-x86_64-unknown-linux-gnu \
    RUSTC_WRAPPER=""
RUN apt-get update \
 && apt-get install -y --no-install-recommends mold \
 && rm -rf /var/lib/apt/lists/*
RUN rustup component add rust-analyzer
COPY <<'EOF' /opt/isoc23-shim.c
#include <stdlib.h>
long __isoc23_strtol(const char *s, char **e, int b) { return strtol(s, e, b); }
long long __isoc23_strtoll(const char *s, char **e, int b) { return strtoll(s, e, b); }
unsigned long __isoc23_strtoul(const char *s, char **e, int b) { return strtoul(s, e, b); }
unsigned long long __isoc23_strtoull(const char *s, char **e, int b) { return strtoull(s, e, b); }
EOF
RUN cc -O2 -fPIC -c /opt/isoc23-shim.c -o /opt/isoc23-shim.o
# RUSTFLAGS replaces config.toml's target rustflags, so its mold link-arg is restated here.
# The rpath lets the binary find the non-glibc libraries (libssl, libcrypto, libz, ...) that the
# bundle carries in lib/, because a task image may lack them (first build: libssl.so.3 missing
# in debian:12-slim).
ENV RUSTFLAGS="-C link-arg=-fuse-ld=mold -C link-arg=/opt/isoc23-shim.o -C link-arg=-Wl,-rpath,\$ORIGIN/../lib"
COPY --from=src . /src
WORKDIR /src
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked --features local-embed \
 && install -d /bundle/bin /bundle/lib \
 && install -m 0755 target/release/codescout /bundle/bin/codescout \
 && install -m 0755 "$(rustup which rust-analyzer)" /bundle/bin/rust-analyzer \
 && cp -a "$(rustc --print sysroot)"/lib/*.so* /bundle/lib/ \
 && ldd /bundle/bin/codescout | awk '$3 ~ /^\// {print $3}' \
    | grep -v -E '/(libc|libm|libpthread|libdl|librt|ld-linux[^/]*)\.so' \
    | xargs -r -I{} cp -L {} /bundle/lib/

FROM debian:12-slim AS verify
COPY --from=codescout /bundle/ /bundle/
COPY --from=node /usr/local/bin/node /bundle/bin/node
COPY --from=node /nodelib/ /bundle/lib/
COPY --from=node /pyright/ /bundle/pyright/
COPY --from=node /pyright-version.txt /bundle/
COPY <<'EOF' /bundle/bin/pyright-langserver
#!/bin/sh
# node has no rpath; its non-glibc libraries (libatomic, ...) are in the bundle's lib/.
LD_LIBRARY_PATH=/opt/cs/lib exec /opt/cs/bin/node /opt/cs/pyright/lib/node_modules/pyright/langserver.index.js "$@"
EOF
RUN chmod 0755 /bundle/bin/pyright-langserver \
 && /bundle/bin/codescout --version > /bundle/versions.txt \
 && /bundle/bin/rust-analyzer --version >> /bundle/versions.txt \
 && LD_LIBRARY_PATH=/bundle/lib /bundle/bin/node --version >> /bundle/versions.txt \
 && cat /bundle/pyright-version.txt >> /bundle/versions.txt \
 && sha256sum /bundle/bin/codescout /bundle/bin/rust-analyzer /bundle/bin/node > /bundle/sha256.txt

# Only /bundle leaves the build (docker build --output type=local).
FROM scratch AS out
COPY --from=verify /bundle/ /bundle/
