# Chaft invite redemption coordinator

The coordinator orders redemption and revocation for shareable workspace invites configured to use it. It stores signed registration metadata and issued permits. Peers exchange workspace keys, access envelopes, and message history separately.

Generate a dedicated signing key and print its public key for client configuration.

```sh
umask 077
openssl rand -out coordinator.key 32
chaft-invite-redemption --key-file coordinator.key --print-public-key
```

Run the coordinator with its persistent local database.

```sh
chaft-invite-redemption --key-file coordinator.key --database redemptions.sqlite
```

The HTTP listener defaults to `127.0.0.1:8787`. For remote clients, route HTTPS through a TLS reverse proxy to the local listener. Keep one authoritative database on durable local storage. Do not run from independent database copies or restore earlier state under the same signing key. Either can allow an invitation to be redeemed twice. Keep the signing key and database available across ordinary restarts.

The service accepts signed JSON at `POST /v1/register`, `POST /v1/redeem`, and `POST /v1/revoke`. Registration fixes the issuer, capability key, use limit, and expiry. A successful redemption returns a coordinator-signed permit for the claimant's exact request. An exact retry returns the same permit across restarts. Revocation blocks new permits when the coordinator commits it. Previously issued permits remain valid.


## Configure participating Chaft devices

Use compatible builds throughout the workspace before enabling coordinated
redemption. Its new signed admission event requires an updated reader. Configure
the issuer and every participating member with the same coordinator origin and
public key.

- `CHAFT_INVITE_REDEMPTION_URL` is the coordinator's HTTPS origin. Local testing
  also accepts an HTTP origin with a loopback IP address.
- `CHAFT_INVITE_REDEMPTION_PUBLIC_KEY` is the lowercase hex public key printed
  by the service.

Chaft enables coordinated redemption for newly created Member invites in these
profiles. Issue a new shareable invite after configuring the workspace and
allowing member addresses to sync. The invite carries known signed routes
with expiry timestamps. A reachable member needs the workspace history that
precedes the invite and access to the configured service. Chaft exchanges the
recipient-encrypted access response in the app and opens the workspace
automatically. Invites issued before this setup still use their original
issuer. The issuer can revoke a coordinated invite through the same service.

An authenticated claim receives a signed denial if the invite is expired, revoked, or exhausted. Expired and revoked invites return HTTP 410. Exhausted invites return HTTP 409. Invalid proofs and temporary failures receive ordinary error responses. An exact retry of a previously issued permit still returns the original permit.

## Container deployment

Build the image from the repository root and create one durable volume.

```sh
docker build -f apps/chaft-invite-redemption/Dockerfile -t chaft-invite-redemption .
docker volume create chaft-invite-redemption-data
```

Inject `CHAFT_INVITE_REDEMPTION_SIGNING_SEED_HEX` into the runtime environment from your secret store. Use 32 random bytes encoded as 64 lowercase hexadecimal characters. Retain the same seed for restarts and upgrades.

Run initialization once with the volume mounted at `/data`. It creates `redemptions.sqlite`, prints the coordinator public key and ledger ID, and exits before opening a listener. Initialization fails if the database file already exists.

```sh
docker run --rm \
  --mount type=volume,source=chaft-invite-redemption-data,target=/data \
  --env CHAFT_INVITE_REDEMPTION_SIGNING_SEED_HEX \
  --env CHAFT_INVITE_REDEMPTION_MODE=initialize \
  chaft-invite-redemption
```

Set `CHAFT_INVITE_REDEMPTION_LEDGER_ID` to the printed ledger ID in your runtime configuration. Start a single coordinator with the same volume and signing seed.

```sh
docker run --detach --name chaft-invite-redemption --restart unless-stopped \
  --mount type=volume,source=chaft-invite-redemption-data,target=/data \
  --env CHAFT_INVITE_REDEMPTION_SIGNING_SEED_HEX \
  --env CHAFT_INVITE_REDEMPTION_LEDGER_ID \
  --publish 127.0.0.1:8787:8787 \
  chaft-invite-redemption
```

The entrypoint drops to UID and GID 10001 after setting ownership on the mounted volume. Environments that start the container as UID and GID 10001 must provision write access to `/data` before startup. The container listens on port 8787. Use `GET /healthz` to detect readiness. For remote clients, terminate TLS at a reverse proxy and connect it to the coordinator on a private network or through the published loopback port. Configure participating Chaft devices with the HTTPS origin and the printed public key.

Normal startup requires the original ledger ID and signing key. A missing, blank, or different database prevents startup. An older snapshot of the original ledger retains its ID and may omit completed redemptions. If the current ledger is lost, initialize a new deployment with a new signing seed and reissue links.
