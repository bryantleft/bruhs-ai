#!/usr/bin/env bash
# Run the Rust fixture with a fresh loopback identity trusted by the chosen simulator.
set -euo pipefail
cd "$(dirname "$0")/.."
umask 077
certs=$(mktemp -d)
trap 'rm -rf -- "$certs"' EXIT
cat > "$certs/openssl.cnf" <<'CONFIG'
[req]
distinguished_name = subject
[subject]
[ca]
basicConstraints = critical,CA:true,pathlen:0
keyUsage = critical,keyCertSign,cRLSign
subjectKeyIdentifier = hash
[server]
basicConstraints = critical,CA:false
keyUsage = critical,digitalSignature,keyEncipherment
extendedKeyUsage = serverAuth
subjectAltName = DNS:localhost,IP:127.0.0.1
CONFIG
(
    cd "$certs"
    openssl req -new -x509 -newkey rsa:2048 -nodes -days 7 -sha256 -config openssl.cnf \
        -extensions ca -subj '/CN=Bruhs disposable simulator CA' -keyout ca.key -out ca.pem
    openssl req -new -newkey rsa:2048 -nodes -sha256 -config openssl.cnf \
        -subj '/CN=localhost' -keyout localhost-test-key.pem -out server.csr
    openssl x509 -req -in server.csr -CA ca.pem -CAkey ca.key -CAcreateserial -days 2 \
        -sha256 -extfile openssl.cnf -extensions server -out localhost.pem
) >/dev/null 2>&1
rm "$certs/ca.key"
if [[ -n ${SIMULATOR_UDID:-} ]]; then
    xcrun simctl keychain "$SIMULATOR_UDID" add-root-cert "$certs/ca.pem"
else
    echo "Fixture CA: $certs/ca.pem" >&2
fi
BRUHS_MOBILE_FIXTURE_TLS="$certs" cargo run --locked -p bruhs-core --example mobile_companion_host -- "$@"
