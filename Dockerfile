# The same version as in rust-toolchain.toml, so that rustup does not fetch a second one.
FROM rust:1.100.1-alpine AS build
RUN apk add --no-cache musl-dev nodejs npm
WORKDIR /source

# The tools come first, each from only the files that decide its version,
# so that a change in the source does not install them again.
COPY rust-toolchain.toml ./
RUN rustup toolchain install
COPY Cargo.lock ./
# Without the default features: they are for running tests in a browser, and need
# a C library that does not compile here without more packages.
RUN version=$(grep -A1 '^name = "wasm-bindgen"$' Cargo.lock | sed -n 's/^version = "\(.*\)"$/\1/p') \
    && test -n "$version" \
    && cargo install --locked --no-default-features wasm-bindgen-cli --version "$version"
COPY web/package.json web/package-lock.json web/
RUN npm --prefix=web ci

COPY . .
# The final image has no libraries, so the program must be static. Naming the
# target keeps the flag away from the programs that run during the build, which
# cannot be built that way.
RUN target=$(rustc -vV | sed -n 's/^host: //p') \
    && CARGO_BUILD_TARGET="$target" RUSTFLAGS="-C target-feature=+crt-static" cargo xtask build \
    && program="target/$target/release/ritournelle" \
    && headers=$(readelf -l "$program") \
    && if echo "$headers" | grep -q INTERP; then \
        echo "The program is not static, so it cannot run in the final image." >&2; \
        exit 1; \
    fi \
    && cp "$program" /ritournelle \
    && mkdir /empty

# Nothing but the program.
FROM scratch
COPY --from=build /ritournelle /usr/local/bin/ritournelle
# A new volume takes the owner of the folder that it covers.
COPY --from=build --chown=10001:10001 /empty /data
# SQLite needs a place for temporary files, and there is no /tmp.
ENV RITOURNELLE_DATA=/data \
    RITOURNELLE_LISTEN=0.0.0.0:8080 \
    SQLITE_TMPDIR=/data
USER 10001:10001
VOLUME /data
EXPOSE 8080
# Asked every second while starting, so that nothing waits 30 seconds for the first answer.
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --start-interval=1s \
    CMD ["ritournelle", "health"]
ENTRYPOINT ["ritournelle"]
CMD ["serve"]
