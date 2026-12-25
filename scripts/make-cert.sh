#!/usr/bin/env bash
set -euo pipefail

# Creates a local self-signed code-signing certificate in the login keychain
# so macOS TCC permissions (Input Monitoring / Accessibility) survive rebuilds.

CERT_NAME="${1:-WisecocoBar Local Dev}"
KEYCHAIN="$HOME/Library/Keychains/login.keychain-db"

if security find-identity -v -p codesigning "$KEYCHAIN" 2>/dev/null | grep -q "$CERT_NAME"; then
  echo "Certificate '$CERT_NAME' already exists in $KEYCHAIN"
  security find-identity -v -p codesigning "$KEYCHAIN" | grep "$CERT_NAME"
  exit 0
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

cat > "$TMP_DIR/cert.cfg" <<EOF
[ req ]
distinguished_name = req_distinguished_name
x509_extensions = codesign_ext
prompt = no

[ req_distinguished_name ]
CN = $CERT_NAME
O = WisecocoBar Local Development

[ codesign_ext ]
basicConstraints = critical, CA:false
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
subjectKeyIdentifier = hash
EOF

openssl req -x509 -newkey rsa:2048 -nodes \
  -keyout "$TMP_DIR/key.pem" \
  -out "$TMP_DIR/cert.pem" \
  -days 3650 \
  -config "$TMP_DIR/cert.cfg" 2>/dev/null

openssl pkcs12 -export \
  -inkey "$TMP_DIR/key.pem" \
  -in "$TMP_DIR/cert.pem" \
  -out "$TMP_DIR/cert.p12" \
  -passout pass:wisecoco \
  -name "$CERT_NAME" 2>/dev/null

security import "$TMP_DIR/cert.p12" -k "$KEYCHAIN" -P wisecoco -T /usr/bin/codesign
security add-trusted-cert -d -r trustRoot -k "$KEYCHAIN" "$TMP_DIR/cert.pem" || true

echo "Created and imported '$CERT_NAME'. Verify with:"
echo "  security find-identity -v -p codesigning"
