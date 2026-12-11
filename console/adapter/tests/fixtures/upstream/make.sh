#!/bin/sh
# Makes the upstream client's test certificates, once, for the adapter
# host's laws (console/adapter/src/egress/config/tests.rs). Test only:
# nothing here is used outside console/adapter's tests, and no key here is
# any installation's. Each certificate is self-signed with a P-256 key.
#
# The upstream's side: a and b (its current and next key) and c (a key in
# no pinned set) for upstream.test, valid for 1000 years; short for
# upstream.test, valid for 100 years; elsewhere for elsewhere.test, valid
# for 1000 years. The factory's side: client long (1000 years), client
# short (100 years) and client other (a client the laws' upstream does not
# pin), and client mismatch, a key no certificate here holds. The laws
# read the dates with a clock they set, so no certificate is made in the
# past. Each .spki is the sha256 of the subject public key in lower case
# hex, as openssl computes it, the form of TEHAS_ADAPTER_UPSTREAM_SPKI.
# Each key is kept as <name>-key.pem, a name the repository tracks: these
# keys are made public on purpose, and are no installation's secret.
#
# Run from this directory: sh make.sh
set -eu
cert() {
	name=$1
	days=$2
	subj=$3
	shift 3
	openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes \
		-keyout "$name-key.pem" -out "$name.pem" -days "$days" -subj "$subj" "$@" 2>/dev/null
	openssl x509 -in "$name.pem" -pubkey -noout |
		openssl pkey -pubin -outform DER |
		openssl dgst -sha256 -r | cut -d' ' -f1 >"$name.spki"
}
for u in a b c; do
	cert "upstream-$u" 365000 "/CN=upstream.test" -addext "subjectAltName=DNS:upstream.test"
done
cert upstream-short 36500 "/CN=upstream.test" -addext "subjectAltName=DNS:upstream.test"
cert upstream-elsewhere 365000 "/CN=elsewhere.test" -addext "subjectAltName=DNS:elsewhere.test"
cert client-long 365000 "/CN=adapter test client long"
cert client-short 36500 "/CN=adapter test client short"
cert client-other 365000 "/CN=adapter test client other"
openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-256 -out client-mismatch-key.pem 2>/dev/null
