# One container for everything above the bitstream.
#
# Native arm64 on Apple Silicon on purpose: Spade, Rust, iverilog/verilator and QEMU are all
# arm64-clean, so the edit-build-simulate loop is fast. Quartus is the one amd64-only piece,
# and it stays in its own container (quartus.sh) reached over the host socket — see
# docker-outside-of-docker in devcontainer.json.
FROM debian:bookworm-slim

ENV DEBIAN_FRONTEND=noninteractive \
    LANG=C.UTF-8 \
    CARGO_HOME=/usr/local/cargo \
    RUSTUP_HOME=/usr/local/rustup \
    PATH=/usr/local/cargo/bin:/opt/pf/bin:$PATH

# --- base tools + the whole L1/L2 simulation stack -------------------------------
RUN apt-get update && apt-get install -y --no-install-recommends \
        build-essential cmake pkg-config git curl ca-certificates sudo \
        python3 python3-pip python3-venv \
        iverilog verilator yosys \
        qemu-system-misc qemu-system-x86 \
        binutils-riscv64-unknown-elf \
        gdb-multiarch \
        liblzma-dev libssl-dev \
        vim less jq ripgrep \
    && rm -rf /var/lib/apt/lists/*

# --- Rust: host toolchain + bare-metal targets -----------------------------------
# Same version and same six targets as rust-toolchain.toml at the repository root: the image is
# built before the mount exists, so it cannot read that file, but the two must not disagree or the
# container would spend its first `cargo build` downloading a toolchain it nearly has.
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | \
        sh -s -- -y --no-modify-path --default-toolchain 1.100.1 --profile minimal \
    && rustup target add riscv32i-unknown-none-elf riscv32im-unknown-none-elf \
        riscv32imac-unknown-none-elf riscv64gc-unknown-none-elf \
        x86_64-unknown-none aarch64-unknown-none-softfloat \
    && rustup component add rust-src llvm-tools-preview rustfmt clippy \
    && cargo install cargo-binutils --locked \
    && rustup component add rust-analyzer

# --- node, for the debugger extension's TypeScript build (`make vscode`) ----------
RUN apt-get update && apt-get install -y --no-install-recommends nodejs npm \
    && rm -rf /var/lib/apt/lists/*

# --- pf-dev-tools (bitstream reversal, image conversion) -------------------------
RUN python3 -m venv /opt/pf && /opt/pf/bin/pip install --no-cache-dir pf-dev-tools

# --- oss-cad-suite: the simulator stack the host uses ------------------------------
# Debian ships iverilog 11, which cannot parse the APF framework; oss-cad-suite has iverilog 14
# and matches the host exactly. swim's `install-tools` refuses linux-aarch64, so fetch the
# arm64 tarball ourselves. Bump OSS_DATE deliberately, not automatically.
ARG OSS_DATE=2026-11-29
ARG OSS_STAMP=20261129
RUN curl -fL -o /tmp/oss.tgz \
        "https://github.com/YosysHQ/oss-cad-suite-build/releases/download/${OSS_DATE}/oss-cad-suite-linux-arm64-${OSS_STAMP}.tgz" \
    && tar -xzf /tmp/oss.tgz -C /opt \
    && rm /tmp/oss.tgz \
    && /opt/oss-cad-suite/bin/iverilog -V 2>&1 | head -1

ENV PATH=/opt/oss-cad-suite/bin:/usr/local/cargo/bin:/opt/pf/bin:$PATH

# --- Spade build tool -------------------------------------------------------------
RUN cargo install --git https://gitlab.com/spade-lang/swim --locked \
    && strip /usr/local/cargo/bin/swim \
    && cargo install --git https://gitlab.com/spade-lang/spade spade-language-server --locked || \
       echo "spade-language-server not built; the editor will fall back to syntax only"

# login shells reset PATH from /etc/profile on Debian, so make the toolchains survive `bash -l`
RUN printf 'export PATH=/opt/oss-cad-suite/bin:/usr/local/cargo/bin:/opt/pf/bin:$PATH\n' > /etc/profile.d/toolchains.sh

WORKDIR /workspace
