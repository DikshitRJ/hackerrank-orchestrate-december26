# Multi-stage image with the campaign agent binaries.
# Build stage compiles the workspace; the runtime stage adds ffmpeg for the media indexer.
FROM rust:1.99-trixie AS build
WORKDIR /src
COPY . .
RUN cargo build --release --locked --bins

FROM debian:trixie-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates ffmpeg \
    && apt-get clean \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --create-home --uid 1000 agent
COPY --from=build /src/target/release/seed /src/target/release/build-media-index \
    /src/target/release/campaign-agent /src/target/release/evaluate \
    /src/target/release/usage-report /usr/local/bin/
USER agent
WORKDIR /work
CMD ["campaign-agent", "--help"]
